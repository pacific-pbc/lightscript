//! A reference tree OT for docs/ot.md: the document tree, op parsing and
//! normal form, apply, transform, the Markdown projection, the hash chain,
//! and the Jupiter server and client. It is test-only and favors plainness
//! over speed. Signatures are not computed here (docs/ot.md, "Signing").
use super::crdt_reference::{hex, jcs, sha256};
use super::json::Json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::rc::Rc;

/// The greatest index, offset, count or time: 2^53 - 1, so that JavaScript
/// reads every number exactly.
pub const MAX_COUNT: u64 = 9007199254740991;

/// The longest name: an author, a note, an op id, a block id, a type or a
/// key, in characters.
pub const MAX_NAME: usize = 64;

/// The size limits of docs/ot.md, "Limits".
pub const MAX_TEXT_UNITS: usize = 1_048_576;
pub const MAX_INSERT_UNITS: usize = 65_536;
pub const MAX_COMPONENTS: usize = 4_096;
pub const MAX_DEPTH: usize = 64;
pub const MAX_NODES: usize = 131_072;
pub const MAX_KEYS: usize = 64;
pub const MAX_MARKS: usize = 64;
pub const MAX_VALUE_BYTES: usize = 16_384;
/// The cap on the tree's canonical JSON, checked when an op is applied and
/// when a server opens a note at its genesis (docs/ot.md, Limits).
pub const MAX_TREE_BYTES: usize = 16_777_216;
/// The transform budget of one message, in the products of op weights
/// (`op_weight`) its steps cost (docs/ot.md, The server, item 3.11).
pub const TRANSFORM_BUDGET: u64 = 1_048_576;
/// The apply budget of one message, in the charges (`apply_component`) of
/// the components it applies at its base and at the head (docs/ot.md, The
/// server, item 3.11.3).
pub const APPLY_BUDGET: u64 = 4_194_304;
pub const MAX_BATCH_OPS: usize = 1_024;
pub const MAX_MESSAGE_BYTES: usize = 1_048_576;
pub const MAX_BODY_BYTES: usize = 262_144;
/// The cap on a transformed op's canonical JSON, checked by the server
/// before it logs the op (docs/ot.md, The server, item 3.12).
pub const MAX_OP_BYTES: usize = 262_144;
/// The longest attacker text an error message quotes, in scalar values.
pub const MAX_QUOTE: usize = 64;
/// The most members of an op body's `prov`, and the most bytes of its JCS
/// text (docs/ot.md, Messages, item 2.10).
pub const MAX_PROV_KEYS: usize = 64;
pub const MAX_PROV_BYTES: usize = 16_384;
/// The deepest a value may sit below `prov`: a body's `prov` is at depth 4
/// of a message, so a message that carries it stays within `MAX_DEPTH`.
pub const MAX_PROV_DEPTH: usize = MAX_DEPTH - 4;

/// The placeholder unit of an inline atom: U+FFFC OBJECT REPLACEMENT
/// CHARACTER. A mark over that one unit alone is the atom (docs/ot.md,
/// Document model).
pub const ATOM: char = '\u{fffc}';

/// The error kinds of docs/ot.md, "Errors".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    BadComponent,
    BadPath,
    TooManyComponents,
    EmptyComponent,
    NotNormalized,
    InsertTooLong,
    TooManyKeys,
    ValueTooLong,
    LengthMismatch,
    TextTooLong,
    TooDeep,
    TooManyNodes,
    TooManyMarks,
    TreeTooLarge,
    BlockIdReused,
    OpTooLarge,
    EmptyBatch,
    BadSignature,
    BatchTooLarge,
    OpIdReused,
    WrongDocument,
    UnknownRevision,
    RevisionExpired,
    HeadMismatch,
    /// A host rule's kind that is not `<namespace>:<rule>`: a host bug.
    HostRule,
    Unreadable,
    BadAuthor,
    BadDoc,
    BadId,
    BadProv,
    WrongServerKey,
    UnknownServer,
    RetroactiveRotation,
    /// A host rule's kind, `<namespace>:<rule>` (docs/ot.md, The server,
    /// item 8). It is the host's, not this spec's, so `ERROR_KINDS` does not
    /// list it. The text is leaked, so that `ErrorKind` stays `Copy`: a
    /// vector names a few.
    Host(&'static str),
}

pub const ERROR_KINDS: &[ErrorKind] = &[
    ErrorKind::BadComponent,
    ErrorKind::BadPath,
    ErrorKind::TooManyComponents,
    ErrorKind::EmptyComponent,
    ErrorKind::NotNormalized,
    ErrorKind::InsertTooLong,
    ErrorKind::TooManyKeys,
    ErrorKind::ValueTooLong,
    ErrorKind::LengthMismatch,
    ErrorKind::TextTooLong,
    ErrorKind::TooDeep,
    ErrorKind::TooManyNodes,
    ErrorKind::TooManyMarks,
    ErrorKind::TreeTooLarge,
    ErrorKind::BlockIdReused,
    ErrorKind::OpTooLarge,
    ErrorKind::EmptyBatch,
    ErrorKind::BadSignature,
    ErrorKind::BatchTooLarge,
    ErrorKind::OpIdReused,
    ErrorKind::WrongDocument,
    ErrorKind::UnknownRevision,
    ErrorKind::RevisionExpired,
    ErrorKind::HeadMismatch,
    ErrorKind::HostRule,
    ErrorKind::Unreadable,
    ErrorKind::BadAuthor,
    ErrorKind::BadDoc,
    ErrorKind::BadId,
    ErrorKind::BadProv,
    ErrorKind::WrongServerKey,
    ErrorKind::UnknownServer,
    ErrorKind::RetroactiveRotation,
];

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::BadComponent => "bad-component",
            ErrorKind::BadPath => "bad-path",
            ErrorKind::TooManyComponents => "too-many-components",
            ErrorKind::EmptyComponent => "empty-component",
            ErrorKind::NotNormalized => "not-normalized",
            ErrorKind::InsertTooLong => "insert-too-long",
            ErrorKind::TooManyKeys => "too-many-keys",
            ErrorKind::ValueTooLong => "value-too-long",
            ErrorKind::LengthMismatch => "length-mismatch",
            ErrorKind::TextTooLong => "text-too-long",
            ErrorKind::TooDeep => "too-deep",
            ErrorKind::TooManyNodes => "too-many-nodes",
            ErrorKind::TooManyMarks => "too-many-marks",
            ErrorKind::TreeTooLarge => "tree-too-large",
            ErrorKind::BlockIdReused => "block-id-reused",
            ErrorKind::OpTooLarge => "op-too-large",
            ErrorKind::EmptyBatch => "empty-batch",
            ErrorKind::BadSignature => "bad-signature",
            ErrorKind::BatchTooLarge => "batch-too-large",
            ErrorKind::OpIdReused => "op-id-reused",
            ErrorKind::WrongDocument => "wrong-document",
            ErrorKind::UnknownRevision => "unknown-revision",
            ErrorKind::RevisionExpired => "revision-expired",
            ErrorKind::HeadMismatch => "head-mismatch",
            ErrorKind::HostRule => "host-rule",
            ErrorKind::Unreadable => "unreadable",
            ErrorKind::BadAuthor => "bad-author",
            ErrorKind::BadDoc => "bad-doc",
            ErrorKind::BadId => "bad-id",
            ErrorKind::BadProv => "bad-prov",
            ErrorKind::WrongServerKey => "wrong-server-key",
            ErrorKind::UnknownServer => "unknown-server",
            ErrorKind::RetroactiveRotation => "retroactive-rotation",
            ErrorKind::Host(kind) => kind,
        }
    }

    pub fn parse(text: &str) -> Option<ErrorKind> {
        ERROR_KINDS.iter().copied().find(|kind| kind.as_str() == text).or_else(|| Self::host(text))
    }

    /// A host rule's kind, or `None` for a text not of its form.
    pub fn host(text: &str) -> Option<ErrorKind> {
        valid_host_kind(text).then(|| ErrorKind::Host(Box::leak(text.to_string().into_boxed_str())))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtError {
    pub kind: ErrorKind,
    pub message: String,
}

impl fmt::Display for OtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.as_str(), self.message)
    }
}

fn error(kind: ErrorKind, message: impl Into<String>) -> OtError {
    OtError { kind, message: message.into() }
}

/// Whether a scalar value prints nothing, or changes how text around it
/// prints: controls, the format characters of the zero-width,
/// bidirectional and byte-order-mark ranges, the variation selectors
/// U+FE00 to U+FE0F, and the tag characters U+E0000 to U+E007F.
fn non_printing(c: char) -> bool {
    let u = c as u32;
    u < 0x20
        || (0x7f..=0x9f).contains(&u)
        || u == 0xad
        || (0x200b..=0x200f).contains(&u)
        || (0x2028..=0x202e).contains(&u)
        || (0x2060..=0x206f).contains(&u)
        || u == 0x061c
        || (0xfe00..=0xfe0f).contains(&u)
        || (0xfff9..=0xfffb).contains(&u)
        || u == 0xfeff
        || (0xe0000..=0xe007f).contains(&u)
}

/// Attacker text as an error message quotes it: at most `MAX_QUOTE` scalar
/// values, then `…` if it was longer, with `"`, `\` and every non-printing
/// scalar value escaped as in JSON (docs/ot.md, "Errors").
pub fn clip(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(MAX_QUOTE) {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // JSON's escape for a scalar above U+FFFF is its UTF-16 pair.
            c if non_printing(c) => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    if text.chars().nth(MAX_QUOTE).is_some() {
        out.push('…');
    }
    out
}

/// A name: an author, a note, an op id, a block id, a block or mark type,
/// or a key of `meta` or `props`: `[a-z0-9_-]{1,64}`.
pub fn valid_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// A host rule's kind: `<namespace>:<rule>`, each part a name (docs/ot.md,
/// The server, item 8.3).
pub fn valid_host_kind(kind: &str) -> bool {
    kind.split_once(':').is_some_and(|(namespace, rule)| valid_name(namespace) && valid_name(rule))
}

/// A key or a head: 64 lowercase hex digits.
pub fn valid_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// An integer from 0 to 2^53 - 1, from its JSON text: digits only.
fn count(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok().filter(|n| *n <= MAX_COUNT)
}

fn integer(json: &Json) -> Option<u64> {
    match json {
        Json::Number(text) => count(text),
        _ => None,
    }
}

pub fn string(s: &str) -> Json {
    Json::String(s.to_string())
}

pub fn number(n: u64) -> Json {
    Json::Number(n.to_string())
}

pub fn object(members: Vec<(&str, Json)>) -> Json {
    Json::Object(members.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn sorted_keys(members: &[(String, Json)]) -> Vec<&str> {
    let mut keys: Vec<&str> = members.iter().map(|(k, _)| k.as_str()).collect();
    keys.sort();
    keys
}

fn member<'a>(members: &'a [(String, Json)], key: &str) -> &'a Json {
    &members.iter().find(|(k, _)| k == key).unwrap().1
}

fn shaped<'a>(
    json: &'a Json,
    want: &[&str],
    kind: ErrorKind,
    what: &str,
) -> Result<&'a [(String, Json)], OtError> {
    match json {
        Json::Object(members) if sorted_keys(members) == want => Ok(members),
        _ => Err(error(kind, format!("{what} is {{{}}}", want.join(", ")))),
    }
}

// The document tree (docs/ot.md, "Document model").

/// A mark: a type and opaque props. Two marks are one mark when their
/// canonical JSON is one text.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: String,
    pub props: BTreeMap<String, Json>,
}

pub fn mark_json(mark: &Mark) -> Json {
    object(vec![("props", props_json(&mark.props)), ("type", string(&mark.kind))])
}

/// A mark's identity: the JCS text of `{"props", "type"}`. Identities
/// order bytewise over their UTF-8, which is what `str` comparison does.
pub fn mark_key(mark: &Mark) -> String {
    jcs(&mark_json(mark))
}

/// One unit of a block's text: a scalar value and the marks on it, by
/// identity. The marks are shared between the units they cover, so a unit
/// costs a pointer per mark, whatever the mark's size.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub ch: char,
    pub marks: BTreeMap<Rc<str>, Rc<Mark>>,
}

/// A mark set as the units hold it.
fn mark_set(marks: &[Mark]) -> BTreeMap<Rc<str>, Rc<Mark>> {
    marks.iter().map(|m| (Rc::from(mark_key(m).as_str()), Rc::new(m.clone()))).collect()
}

/// A block: a type, opaque props with a stable `id`, one text of marked
/// units, and child blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: String,
    pub props: BTreeMap<String, Json>,
    pub units: Vec<Unit>,
    pub children: Vec<Block>,
}

/// The document: the front matter as opaque props, and the body blocks.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tree {
    pub meta: BTreeMap<String, Json>,
    pub body: Vec<Block>,
}

impl Block {
    pub fn id(&self) -> &str {
        match self.props.get("id") {
            Some(Json::String(id)) => id,
            _ => "",
        }
    }

    pub fn text(&self) -> String {
        self.units.iter().map(|u| u.ch).collect()
    }
}

/// A run of one mark over `[from, to)`, as the snapshot writes marks.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub from: usize,
    pub to: usize,
    pub mark: Mark,
}

/// The maximal runs of every mark on the units, in order of start, then
/// mark key.
pub fn runs(units: &[Unit]) -> Vec<Run> {
    let mut out: Vec<(usize, Rc<str>, Run)> = Vec::new();
    for (i, unit) in units.iter().enumerate() {
        for (key, mark) in &unit.marks {
            if i > 0 && units[i - 1].marks.contains_key(key) {
                continue;
            }
            let mut to = i + 1;
            while to < units.len() && units[to].marks.contains_key(key) {
                to += 1;
            }
            out.push((i, key.clone(), Run { from: i, to, mark: (**mark).clone() }));
        }
    }
    out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    out.into_iter().map(|(_, _, run)| run).collect()
}

/// An opaque value: any JSON under the profile, where every number is an
/// integer from 0 to 2^53 - 1 written as digits.
fn check_opaque(json: &Json) -> Result<(), OtError> {
    match json {
        Json::Null | Json::Bool(_) | Json::String(_) => Ok(()),
        Json::Number(text) => count(text)
            .map(|_| ())
            .ok_or_else(|| error(ErrorKind::BadComponent, "a number is digits, 0 to 2^53 - 1")),
        Json::List(items) => items.iter().try_for_each(check_opaque),
        Json::Object(members) => members.iter().try_for_each(|(_, v)| check_opaque(v)),
    }
}

/// Reads an opaque value; with `limits`, it is at most `MAX_VALUE_BYTES` of
/// canonical JSON.
fn read_opaque(json: &Json, limits: bool) -> Result<Json, OtError> {
    check_opaque(json)?;
    if limits && jcs(json).len() > MAX_VALUE_BYTES {
        return Err(error(ErrorKind::ValueTooLong, format!("a value over {MAX_VALUE_BYTES} bytes")));
    }
    Ok(json.clone())
}

/// Reads `meta` or `props`: name keys, opaque values, at most `MAX_KEYS`.
fn read_props(json: &Json, what: &str, limits: bool) -> Result<BTreeMap<String, Json>, OtError> {
    let Json::Object(members) = json else {
        return Err(error(ErrorKind::BadComponent, format!("{what} is an object")));
    };
    if limits && members.len() > MAX_KEYS {
        return Err(error(ErrorKind::TooManyKeys, format!("{what} has more than {MAX_KEYS} keys")));
    }
    let mut out = BTreeMap::new();
    for (key, value) in members {
        if !valid_name(key) {
            return Err(error(ErrorKind::BadComponent, format!("{what} key `{}` is not a name", clip(key))));
        }
        out.insert(key.clone(), read_opaque(value, limits)?);
    }
    Ok(out)
}

fn name_of(json: &Json, what: &str) -> Result<String, OtError> {
    match json {
        Json::String(s) if valid_name(s) => Ok(s.clone()),
        Json::String(s) => Err(error(ErrorKind::BadComponent, format!("{what} `{}` is not a name", clip(s)))),
        _ => Err(error(ErrorKind::BadComponent, format!("{what} is not a string"))),
    }
}

/// Reads a mark: `{"props", "type"}`.
pub fn read_mark(json: &Json, limits: bool) -> Result<Mark, OtError> {
    let m = shaped(json, &["props", "type"], ErrorKind::BadComponent, "a mark")?;
    Ok(Mark {
        kind: name_of(member(m, "type"), "a mark type")?,
        props: read_props(member(m, "props"), "a mark's props", limits)?,
    })
}

/// Reads a list of marks in normal form: by key, none twice.
fn read_marks(json: &Json, limits: bool) -> Result<Vec<Mark>, OtError> {
    let Json::List(items) = json else {
        return Err(error(ErrorKind::BadComponent, "marks is a list"));
    };
    let marks: Vec<Mark> = items.iter().map(|m| read_mark(m, limits)).collect::<Result<_, _>>()?;
    if marks.windows(2).any(|w| mark_key(&w[0]) >= mark_key(&w[1])) {
        return Err(error(ErrorKind::NotNormalized, "marks are in key order, none twice"));
    }
    if limits && marks.len() > MAX_MARKS {
        return Err(error(ErrorKind::TooManyMarks, format!("more than {MAX_MARKS} marks on one unit")));
    }
    Ok(marks)
}

/// Reads a block value: `{"children", "marks", "props", "text", "type"}`,
/// with `props.id` a name and `marks` the runs of the text's marks in
/// normal form: each `{"from", "props", "to", "type"}` with `from` below
/// `to`, `to` within the text, in order of `from` then mark key, and no two
/// runs of one mark that overlap or touch.
pub fn read_block(json: &Json, limits: bool) -> Result<Block, OtError> {
    let m =
        shaped(json, &["children", "marks", "props", "text", "type"], ErrorKind::BadComponent, "a block")?;
    let kind = name_of(member(m, "type"), "a block type")?;
    let props = read_props(member(m, "props"), "a block's props", limits)?;
    match props.get("id") {
        Some(Json::String(id)) if valid_name(id) => {}
        _ => return Err(error(ErrorKind::BadComponent, "a block's props.id is a name")),
    }
    let Json::String(text) = member(m, "text") else {
        return Err(error(ErrorKind::BadComponent, "a block's text is a string"));
    };
    let mut units: Vec<Unit> = text.chars().map(|ch| Unit { ch, marks: BTreeMap::new() }).collect();
    let (Json::List(marks), Json::List(children)) = (member(m, "marks"), member(m, "children")) else {
        return Err(error(ErrorKind::BadComponent, "a block's marks and children are lists"));
    };
    let mut last: Option<(usize, String)> = None;
    let mut ends: HashMap<String, usize> = HashMap::new();
    for run in marks {
        let r = shaped(run, &["from", "props", "to", "type"], ErrorKind::BadComponent, "a mark run")?;
        let mark = Mark {
            kind: name_of(member(r, "type"), "a mark type")?,
            props: read_props(member(r, "props"), "a mark's props", limits)?,
        };
        let offset = |key: &str| {
            integer(member(r, key))
                .ok_or_else(|| error(ErrorKind::BadComponent, format!("{key} is not 0 to 2^53 - 1")))
        };
        let (from, to) = (offset("from")? as usize, offset("to")? as usize);
        if from >= to || to > units.len() {
            return Err(error(ErrorKind::BadComponent, "a run is not empty and lies within the text"));
        }
        let key = mark_key(&mark);
        if last.as_ref().is_some_and(|(f, k)| (*f, k.as_str()) >= (from, key.as_str())) {
            return Err(error(ErrorKind::NotNormalized, "runs are in order of from, then mark key"));
        }
        if ends.get(&key).is_some_and(|end| *end >= from) {
            return Err(error(ErrorKind::NotNormalized, "two runs of one mark overlap or touch"));
        }
        last = Some((from, key.clone()));
        ends.insert(key.clone(), to);
        let (key, mark): (Rc<str>, Rc<Mark>) = (Rc::from(key.as_str()), Rc::new(mark));
        for unit in &mut units[from..to] {
            unit.marks.insert(key.clone(), mark.clone());
            if limits && unit.marks.len() > MAX_MARKS {
                return Err(error(
                    ErrorKind::TooManyMarks,
                    format!("more than {MAX_MARKS} marks on one unit"),
                ));
            }
        }
    }
    let children = children.iter().map(|j| read_block(j, limits)).collect::<Result<_, _>>()?;
    Ok(Block { kind, props, units, children })
}

/// Reads a tree: `{"body", "meta"}`. The shape and the per-object caps are
/// checked here; the whole-tree caps are `check_tree`'s.
pub fn read_tree(json: &Json) -> Result<Tree, OtError> {
    let m = shaped(json, &["body", "meta"], ErrorKind::BadComponent, "a tree")?;
    let meta = read_props(member(m, "meta"), "meta", true)?;
    let Json::List(body) = member(m, "body") else {
        return Err(error(ErrorKind::BadComponent, "body is a list"));
    };
    let body = body.iter().map(|j| read_block(j, true)).collect::<Result<_, _>>()?;
    let tree = Tree { meta, body };
    check_tree(&tree)?;
    Ok(tree)
}

fn props_json(props: &BTreeMap<String, Json>) -> Json {
    Json::Object(props.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

pub fn run_json(run: &Run) -> Json {
    object(vec![
        ("from", number(run.from as u64)),
        ("props", props_json(&run.mark.props)),
        ("to", number(run.to as u64)),
        ("type", string(&run.mark.kind)),
    ])
}

pub fn block_json(block: &Block) -> Json {
    object(vec![
        ("children", Json::List(block.children.iter().map(block_json).collect())),
        ("marks", Json::List(runs(&block.units).iter().map(run_json).collect())),
        ("props", props_json(&block.props)),
        ("text", Json::String(block.text())),
        ("type", string(&block.kind)),
    ])
}

pub fn tree_json(tree: &Tree) -> Json {
    object(vec![
        ("body", Json::List(tree.body.iter().map(block_json).collect())),
        ("meta", props_json(&tree.meta)),
    ])
}

/// The depth of a JSON value's deepest value, the value itself at 0: the
/// count the JSON profile caps at 64 (docs/ot.md, The wire reader, item
/// 3.3). An empty list or object is as deep as a scalar.
pub fn json_depth(json: &Json) -> usize {
    match json {
        Json::List(items) => items.iter().map(|item| 1 + json_depth(item)).max().unwrap_or(0),
        Json::Object(members) => members.iter().map(|(_, v)| 1 + json_depth(v)).max().unwrap_or(0),
        _ => 0,
    }
}

fn props_depth(props: &BTreeMap<String, Json>) -> usize {
    props.values().map(|v| 1 + json_depth(v)).max().unwrap_or(0)
}

/// The depth of a block's snapshot as JSON, the block object at 0: the
/// same count `json_depth` gives for `block_json`, without building it.
fn block_depth(block: &Block) -> usize {
    let children = block.children.iter().map(|c| 1 + block_depth(c)).max().unwrap_or(0);
    let marks = runs(&block.units).iter().map(|r| 1 + 1 + props_depth(&r.mark.props)).max().unwrap_or(0);
    1 + children.max(marks).max(props_depth(&block.props))
}

/// The depth of the tree's snapshot as JSON, the root object at 0.
pub fn tree_depth(tree: &Tree) -> usize {
    let body = tree.body.iter().map(|b| 1 + block_depth(b)).max().unwrap_or(0);
    1 + body.max(props_depth(&tree.meta))
}

fn count_units(blocks: &[Block]) -> usize {
    blocks.iter().map(|b| b.units.len() + count_units(&b.children)).sum()
}

fn count_blocks(blocks: &[Block]) -> usize {
    blocks.iter().map(|b| 1 + count_blocks(&b.children)).sum()
}

fn collect_ids<'a>(blocks: &'a [Block], ids: &mut HashSet<&'a str>) -> Result<(), OtError> {
    for block in blocks {
        if !ids.insert(block.id()) {
            return Err(error(
                ErrorKind::BlockIdReused,
                format!("two blocks with the id `{}`", clip(block.id())),
            ));
        }
        collect_ids(&block.children, ids)?;
    }
    Ok(())
}

fn most_keys(blocks: &[Block]) -> usize {
    blocks.iter().map(|b| b.props.len().max(most_keys(&b.children))).max().unwrap_or(0)
}

fn most_marks(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|b| b.units.iter().map(|u| u.marks.len()).max().unwrap_or(0).max(most_marks(&b.children)))
        .max()
        .unwrap_or(0)
}

/// The block ids of a subtree, in order.
pub fn block_ids(blocks: &[Block]) -> Vec<String> {
    let mut out = Vec::new();
    for block in blocks {
        out.push(block.id().to_string());
        out.extend(block_ids(&block.children));
    }
    out
}

/// The canonical JSON bytes of a tree: the size the tree cap holds.
pub fn tree_bytes(tree: &Tree) -> usize {
    jcs(&tree_json(tree)).len()
}

/// The whole-tree caps (docs/ot.md, Limits): text units, blocks, depth,
/// keys per object, no two blocks with one id, and canonical bytes. Marks
/// per unit too, since a client skips these caps on a logged op.
pub fn check_tree(tree: &Tree) -> Result<(), OtError> {
    check_counts(tree)?;
    collect_ids(&tree.body, &mut HashSet::new())?;
    check_bytes(tree)
}

/// The caps of `check_tree` before the block ids: text units, blocks,
/// depth, keys per object and marks per unit.
pub fn check_counts(tree: &Tree) -> Result<(), OtError> {
    let units = count_units(&tree.body);
    if units > MAX_TEXT_UNITS {
        return Err(error(ErrorKind::TextTooLong, format!("the tree has {units} units of text")));
    }
    let nodes = count_blocks(&tree.body);
    if nodes > MAX_NODES {
        return Err(error(ErrorKind::TooManyNodes, format!("the tree has {nodes} blocks")));
    }
    let depth = tree_depth(tree);
    if depth > MAX_DEPTH {
        return Err(error(ErrorKind::TooDeep, format!("the tree is {depth} deep")));
    }
    let keys = tree.meta.len().max(most_keys(&tree.body));
    if keys > MAX_KEYS {
        return Err(error(ErrorKind::TooManyKeys, format!("an object with {keys} keys")));
    }
    let marks = most_marks(&tree.body);
    if marks > MAX_MARKS {
        return Err(error(ErrorKind::TooManyMarks, format!("a unit with {marks} marks")));
    }
    Ok(())
}

/// The last cap of `check_tree`: the tree's canonical bytes.
pub fn check_bytes(tree: &Tree) -> Result<(), OtError> {
    let bytes = tree_bytes(tree);
    if bytes > MAX_TREE_BYTES {
        return Err(error(ErrorKind::TreeTooLarge, format!("the tree is {bytes} bytes of canonical JSON")));
    }
    Ok(())
}

// Ops (docs/ot.md, "Ops").

/// What a path names below its block: the block itself (a node, or a slot
/// for an insert or a move's destination), its type, its text, one of its
/// props, or, with no block, a key of `meta`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tail {
    Node,
    Type,
    Text,
    Prop(String),
    Meta(String),
}

/// An address: the block's index path, then the tail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Addr {
    pub block: Vec<u64>,
    pub tail: Tail,
}

/// An inserted value: a block at a block slot, or an opaque value at a key.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Block(Block),
    Opaque(Json),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Component {
    /// `{"i": value, "p": path}`
    Insert { at: Addr, value: Value },
    /// `{"d": true, "p": path}`
    Delete { at: Addr },
    /// `{"m": to, "p": from}`: `to` is a slot in the tree after the node is
    /// removed.
    Move { from: Vec<u64>, to: Vec<u64> },
    /// `{"p": path, "r": value}`: a type (a name) or an opaque value.
    Replace { at: Addr, value: Json },
    /// `{"at": offset, "marks": [mark, ...], "p": text path, "ti": text}`:
    /// every inserted unit carries the marks.
    TextInsert { block: Vec<u64>, at: u64, text: Vec<char>, marks: Vec<Mark> },
    /// `{"at": offset, "p": text path, "td": count}`
    TextDelete { block: Vec<u64>, at: u64, count: u64 },
    /// `{"at": offset, "mf": mark, "n": count, "p": text path}` adds the
    /// mark to the units of the range; `{"at", "mu", "n", "p"}` removes it.
    Format { block: Vec<u64>, at: u64, count: u64, mark: Mark, add: bool },
}

/// An op: its components, applied left to right, each in normal form.
pub type Op = Vec<Component>;

fn block_path_json(block: &[u64]) -> Vec<Json> {
    let mut path = Vec::new();
    for (i, index) in block.iter().enumerate() {
        path.push(string(if i == 0 { "body" } else { "children" }));
        path.push(number(*index));
    }
    path
}

pub fn addr_json(addr: &Addr) -> Json {
    let mut path = block_path_json(&addr.block);
    match &addr.tail {
        Tail::Node => {}
        Tail::Type => path.push(string("type")),
        Tail::Text => path.push(string("text")),
        Tail::Prop(key) => path.extend([string("props"), string(key)]),
        Tail::Meta(key) => path.extend([string("meta"), string(key)]),
    }
    Json::List(path)
}

fn text_addr(block: &[u64]) -> Json {
    addr_json(&Addr { block: block.to_vec(), tail: Tail::Text })
}

fn value_json(value: &Value) -> Json {
    match value {
        Value::Block(block) => block_json(block),
        Value::Opaque(json) => json.clone(),
    }
}

pub fn component_json(component: &Component) -> Json {
    match component {
        Component::Insert { at, value } => object(vec![("i", value_json(value)), ("p", addr_json(at))]),
        Component::Delete { at } => object(vec![("d", Json::Bool(true)), ("p", addr_json(at))]),
        Component::Move { from, to } => {
            object(vec![("m", Json::List(block_path_json(to))), ("p", Json::List(block_path_json(from)))])
        }
        Component::Replace { at, value } => object(vec![("p", addr_json(at)), ("r", value.clone())]),
        Component::TextInsert { block, at, text, marks } => object(vec![
            ("at", number(*at)),
            ("marks", Json::List(marks.iter().map(mark_json).collect())),
            ("p", text_addr(block)),
            ("ti", Json::String(text.iter().collect())),
        ]),
        Component::TextDelete { block, at, count } => {
            object(vec![("at", number(*at)), ("p", text_addr(block)), ("td", number(*count))])
        }
        Component::Format { block, at, count, mark, add } => object(vec![
            ("at", number(*at)),
            (if *add { "mf" } else { "mu" }, mark_json(mark)),
            ("n", number(*count)),
            ("p", text_addr(block)),
        ]),
    }
}

pub fn op_json(op: &[Component]) -> Json {
    Json::List(op.iter().map(component_json).collect())
}

/// The canonical JSON bytes of an op alone, the size the server caps after
/// a transform. It is summed from the components without writing the text,
/// since the server checks it at every transform step; the oracle checks
/// that it equals the JCS text's length.
pub fn op_bytes(op: &[Component]) -> usize {
    2 + op.iter().map(component_bytes).sum::<usize>() + op.len().saturating_sub(1)
}

fn digits(n: u64) -> usize {
    n.to_string().len()
}

/// The JCS length of a string, quotes included.
fn string_bytes(text: &str) -> usize {
    2 + text
        .chars()
        .map(|c| match c {
            '"' | '\\' | '\u{8}' | '\u{c}' | '\n' | '\r' | '\t' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        })
        .sum::<usize>()
}

/// The JCS length of a path.
fn addr_bytes(addr: &Addr) -> usize {
    if let Tail::Meta(key) = &addr.tail {
        return 9 + string_bytes(key);
    }
    let mut n = 2 + 6 + 1 + digits(addr.block[0]);
    for index in &addr.block[1..] {
        n += 12 + digits(*index);
    }
    n + match &addr.tail {
        Tail::Node => 0,
        Tail::Type | Tail::Text => 7,
        Tail::Prop(key) => 9 + string_bytes(key),
        Tail::Meta(_) => unreachable!(),
    }
}

fn text_addr_bytes(block: &[u64]) -> usize {
    addr_bytes(&Addr { block: block.to_vec(), tail: Tail::Text })
}

fn marks_bytes(marks: &[Mark]) -> usize {
    2 + marks.iter().map(|m| mark_key(m).len()).sum::<usize>() + marks.len().saturating_sub(1)
}

/// The JCS length of one component.
fn component_bytes(component: &Component) -> usize {
    match component {
        Component::Insert { at, value } => 11 + jcs(&value_json(value)).len() + addr_bytes(at),
        Component::Delete { at } => 15 + addr_bytes(at),
        Component::Move { from, to } => {
            11 + addr_bytes(&Addr { block: to.clone(), tail: Tail::Node })
                + addr_bytes(&Addr { block: from.clone(), tail: Tail::Node })
        }
        Component::Replace { at, value } => 11 + addr_bytes(at) + jcs(value).len(),
        Component::TextInsert { block, at, text, marks } => {
            27 + digits(*at)
                + marks_bytes(marks)
                + text_addr_bytes(block)
                + string_bytes(&text.iter().collect::<String>())
        }
        Component::TextDelete { block, at, count } => {
            18 + digits(*at) + text_addr_bytes(block) + digits(*count)
        }
        Component::Format { block, at, count, mark, .. } => {
            23 + digits(*at) + mark_key(mark).len() + digits(*count) + text_addr_bytes(block)
        }
    }
}

/// Reads a path (docs/ot.md, Paths): `["meta", key]`, or `["body", i]`
/// then any number of `["children", j]`, then an optional tail.
fn read_addr(json: &Json) -> Result<Addr, OtError> {
    let bad = |why: &str| error(ErrorKind::BadPath, why.to_string());
    let Json::List(segments) = json else {
        return Err(bad("a path is a list"));
    };
    let key = |i: usize| -> Result<String, OtError> {
        match segments.get(i) {
            Some(Json::String(s)) if valid_name(s) => Ok(s.clone()),
            Some(Json::String(s)) => Err(bad(&format!("key `{}` is not a name", clip(s)))),
            _ => Err(bad(&format!("segment {i}: expected a key"))),
        }
    };
    let index = |i: usize| -> Result<u64, OtError> {
        match segments.get(i) {
            Some(Json::Number(text)) => count(text).ok_or_else(|| bad(&format!("segment {i}: a bad index"))),
            _ => Err(bad(&format!("segment {i}: expected an index"))),
        }
    };
    let word = |i: usize| match segments.get(i) {
        Some(Json::String(s)) => Some(s.as_str()),
        _ => None,
    };
    if segments.len() > MAX_DEPTH {
        return Err(bad(&format!("a path of more than {MAX_DEPTH} segments")));
    }
    if word(0) == Some("meta") {
        if segments.len() != 2 {
            return Err(bad("a meta path is [\"meta\", key]"));
        }
        return Ok(Addr { block: Vec::new(), tail: Tail::Meta(key(1)?) });
    }
    if word(0) != Some("body") {
        return Err(bad("a path starts with body or meta"));
    }
    let mut block = vec![index(1)?];
    let mut i = 2;
    while word(i) == Some("children") {
        block.push(index(i + 1)?);
        i += 2;
    }
    let tail = match word(i) {
        None if i == segments.len() => Tail::Node,
        Some("type") if i + 1 == segments.len() => Tail::Type,
        Some("text") if i + 1 == segments.len() => Tail::Text,
        Some("props") if i + 2 == segments.len() => Tail::Prop(key(i + 1)?),
        _ => return Err(bad(&format!("segment {i}: not a block path or a known tail"))),
    };
    Ok(Addr { block, tail })
}

/// Reads an op from its JSON. The checks run in the order of docs/ot.md,
/// "Errors": the component count, then for each component in reading
/// order: shape, path, value shape, empty, normal form, then the caps.
pub fn parse_op(json: &Json) -> Result<Op, OtError> {
    read_op(json, true, true)
}

/// Reads a local edit op from its JSON: non-empty and with every per-component
/// cap enforced, but without the wire `MAX_COMPONENTS` cap, since a client's
/// `send` splits ops past `MAX_COMPONENTS` (docs/ot.md, The client, item 2.1;
/// Scenario vectors, item 2.1).
pub fn parse_local_op(json: &Json) -> Result<Op, OtError> {
    read_op(json, true, false)
}

/// Reads a transformed op from a log entry: in normal form, but not held to
/// the component, insert, key, mark and value caps, which bind an op on the
/// wire, and possibly of no components. A transform can split a delete or a
/// format around concurrent inserts, and can drop every component of an op
/// (docs/ot.md, Signing, item 6.7.4).
pub fn parse_logged_op(json: &Json) -> Result<Op, OtError> {
    read_op(json, false, false)
}

fn read_op(json: &Json, limits: bool, count_cap: bool) -> Result<Op, OtError> {
    let Json::List(items) = json else {
        return Err(error(ErrorKind::BadComponent, "an op is a list of components"));
    };
    // An op on the wire carries an edit. A transform can leave an op of no
    // components, which the log keeps (docs/ot.md, Components, item 1).
    if limits && items.is_empty() {
        return Err(error(ErrorKind::EmptyComponent, "an op of no components"));
    }
    if count_cap && items.len() > MAX_COMPONENTS {
        return Err(error(ErrorKind::TooManyComponents, format!("more than {MAX_COMPONENTS} components")));
    }
    items
        .iter()
        .enumerate()
        .map(|(i, item)| read_component(item, limits).map_err(|e| prefixed(i, e)))
        .collect()
}

fn prefixed(i: usize, e: OtError) -> OtError {
    OtError { kind: e.kind, message: format!("component {i}: {}", e.message) }
}

fn read_component(json: &Json, limits: bool) -> Result<Component, OtError> {
    let bad = |why: &str| error(ErrorKind::BadComponent, why.to_string());
    let bad_path = |why: &str| error(ErrorKind::BadPath, why.to_string());
    let Json::Object(members) = json else {
        return Err(bad("a component is an object"));
    };
    let keys = sorted_keys(members);
    let kind = match keys.as_slice() {
        ["i", "p"] => "i",
        ["d", "p"] => "d",
        ["m", "p"] => "m",
        ["p", "r"] => "r",
        ["at", "marks", "p", "ti"] => "ti",
        ["at", "p", "td"] => "td",
        ["at", "mf", "n", "p"] => "mf",
        ["at", "mu", "n", "p"] => "mu",
        _ => {
            return Err(bad(
                "a component is {i, p}, {d, p}, {m, p}, {p, r}, {at, marks, p, ti}, {at, p, td}, {at, mf, n, p} or {at, mu, n, p}",
            ));
        }
    };
    if kind == "d" && !matches!(member(members, "d"), Json::Bool(true)) {
        return Err(bad("d is true"));
    }
    let addr = read_addr(member(members, "p"))?;
    let offset = |key: &str| {
        integer(member(members, key)).ok_or_else(|| bad(&format!("{key} is an integer from 0 to 2^53 - 1")))
    };
    if let Tail::Prop(key) = &addr.tail
        && key == "id"
    {
        return Err(bad_path("a block's props.id never changes"));
    }
    match kind {
        "i" => {
            let value = match &addr.tail {
                Tail::Node => Value::Block(read_block(member(members, "i"), limits)?),
                Tail::Prop(_) | Tail::Meta(_) => Value::Opaque(read_opaque(member(members, "i"), limits)?),
                Tail::Type | Tail::Text => return Err(bad_path("an insert goes at a block slot or a key")),
            };
            Ok(Component::Insert { at: addr, value })
        }
        "d" => {
            if matches!(addr.tail, Tail::Type | Tail::Text) {
                return Err(bad_path("a delete names a block or a key"));
            }
            Ok(Component::Delete { at: addr })
        }
        "m" => {
            if addr.tail != Tail::Node {
                return Err(bad_path("a move's source is a block"));
            }
            let to = read_addr(member(members, "m"))?;
            if to.tail != Tail::Node {
                return Err(bad_path("a move's destination is a block slot"));
            }
            if to.block == addr.block {
                return Err(error(ErrorKind::NotNormalized, "a move to its own place"));
            }
            Ok(Component::Move { from: addr.block, to: to.block })
        }
        "r" => {
            let value = match &addr.tail {
                Tail::Type => Json::String(name_of(member(members, "r"), "a block type")?),
                Tail::Prop(_) | Tail::Meta(_) => read_opaque(member(members, "r"), limits)?,
                _ => return Err(bad_path("a replace names a type or a key")),
            };
            Ok(Component::Replace { at: addr, value })
        }
        _ => {
            if addr.tail != Tail::Text {
                return Err(bad_path("a text op names a block's text"));
            }
            let at = offset("at")?;
            match kind {
                "ti" => {
                    let Json::String(text) = member(members, "ti") else {
                        return Err(bad("ti is a string"));
                    };
                    if text.is_empty() {
                        return Err(error(ErrorKind::EmptyComponent, "an empty ti"));
                    }
                    let marks = read_marks(member(members, "marks"), limits)?;
                    let units = text.chars().count();
                    if limits && units > MAX_INSERT_UNITS {
                        return Err(error(ErrorKind::InsertTooLong, format!("a ti of {units} units")));
                    }
                    Ok(Component::TextInsert { block: addr.block, at, text: text.chars().collect(), marks })
                }
                "td" => {
                    let n = offset("td")?;
                    if n == 0 {
                        return Err(error(ErrorKind::EmptyComponent, "a td of 0"));
                    }
                    Ok(Component::TextDelete { block: addr.block, at, count: n })
                }
                _ => {
                    let mark = read_mark(member(members, kind), limits)?;
                    let n = offset("n")?;
                    if n == 0 {
                        return Err(error(ErrorKind::EmptyComponent, "a format of 0 units"));
                    }
                    Ok(Component::Format { block: addr.block, at, count: n, mark, add: kind == "mf" })
                }
            }
        }
    }
}

// Apply (docs/ot.md, "Apply").

fn block_at_mut<'a>(tree: &'a mut Tree, path: &[u64]) -> Option<&'a mut Block> {
    let (first, rest) = path.split_first()?;
    let mut block = tree.body.get_mut(*first as usize)?;
    for index in rest {
        block = block.children.get_mut(*index as usize)?;
    }
    Some(block)
}

/// The list a block path's last index selects from: the body for a path of
/// one index, else the parent's children.
fn list_at_mut<'a>(tree: &'a mut Tree, path: &[u64]) -> Option<&'a mut Vec<Block>> {
    if path.len() <= 1 {
        return Some(&mut tree.body);
    }
    block_at_mut(tree, &path[..path.len() - 1]).map(|b| &mut b.children)
}

fn mismatch(why: &str) -> OtError {
    error(ErrorKind::LengthMismatch, why.to_string())
}

fn key_insert(props: &mut BTreeMap<String, Json>, key: &str, value: Json) -> Result<(), OtError> {
    if props.contains_key(key) {
        return Err(mismatch(&format!("the key `{key}` is already present")));
    }
    props.insert(key.to_string(), value);
    Ok(())
}

fn key_delete(props: &mut BTreeMap<String, Json>, key: &str) -> Result<(), OtError> {
    props.remove(key).map(|_| ()).ok_or_else(|| mismatch(&format!("no key `{key}`")))
}

fn key_replace(props: &mut BTreeMap<String, Json>, key: &str, value: Json) -> Result<(), OtError> {
    match props.get_mut(key) {
        Some(slot) => {
            *slot = value;
            Ok(())
        }
        None => Err(mismatch(&format!("no key `{key}`"))),
    }
}

/// The units of a text range, checked against the text's length.
fn range(block: &mut Block, at: u64, count: u64) -> Result<&mut [Unit], OtError> {
    let len = block.units.len() as u64;
    if count > len || at > len - count {
        return Err(mismatch("a range past the text's end"));
    }
    Ok(&mut block.units[at as usize..(at + count) as usize])
}

/// The part of a component's apply charge that its path makes (docs/ot.md,
/// The server, item 3.11.3): the length of each block list the path indexes
/// into, from the body down to the list that holds its block or slot.
pub fn path_charge(tree: &Tree, path: &[u64]) -> u64 {
    let mut list = &tree.body;
    let mut total = 0u64;
    for (depth, index) in path.iter().enumerate() {
        total += list.len() as u64;
        if depth + 1 < path.len() {
            match list.get(*index as usize) {
                Some(block) => list = &block.children,
                None => return total,
            }
        }
    }
    total
}

/// The part of an edit's charge that its block makes: the block's text units
/// plus its runs, as it stands before the edit.
pub fn block_charge(block: &Block) -> u64 {
    (block.units.len() + runs(&block.units).len()) as u64
}

/// Applies one component in place, and gives its charge in the apply budget
/// (docs/ot.md, The server, item 3.11.3) before the floor of one: its path's
/// lists (`path_charge`), a move's both paths, its destination in the tree
/// without the block, and for an edit of a block's text, marks, type or
/// props, the block (`block_charge`). A component on `meta` costs 1.
fn apply_component(tree: &mut Tree, component: &Component, count: bool) -> Result<u64, OtError> {
    // An apply that keeps no charge, such as a TP1 check, counts nothing.
    let lists = |tree: &Tree, path: &[u64]| -> u64 { if count { path_charge(tree, path) } else { 0 } };
    let edit = |tree: &Tree, path: &[u64]| -> u64 {
        if count { path_charge(tree, path) + find_block(tree, path).map_or(0, block_charge) } else { 0 }
    };
    match component {
        Component::Insert { at, value } => match (&at.tail, value) {
            (Tail::Node, Value::Block(block)) => {
                let charge = lists(tree, &at.block);
                let list = list_at_mut(tree, &at.block).ok_or_else(|| mismatch("no such block list"))?;
                let index = *at.block.last().unwrap() as usize;
                if index > list.len() {
                    return Err(mismatch("a block slot past the list's end"));
                }
                list.insert(index, block.clone());
                Ok(charge)
            }
            (Tail::Meta(key), Value::Opaque(json)) => {
                key_insert(&mut tree.meta, key, json.clone()).map(|()| 1)
            }
            (Tail::Prop(key), Value::Opaque(json)) => {
                let charge = edit(tree, &at.block);
                let block = block_at_mut(tree, &at.block).ok_or_else(|| mismatch("no such block"))?;
                key_insert(&mut block.props, key, json.clone()).map(|()| charge)
            }
            _ => unreachable!("the parser pairs each value with its slot"),
        },
        Component::Delete { at } => match &at.tail {
            Tail::Node => {
                let charge = lists(tree, &at.block);
                let list = list_at_mut(tree, &at.block).ok_or_else(|| mismatch("no such block list"))?;
                let index = *at.block.last().unwrap() as usize;
                if index >= list.len() {
                    return Err(mismatch("no such block"));
                }
                list.remove(index);
                Ok(charge)
            }
            Tail::Meta(key) => key_delete(&mut tree.meta, key).map(|()| 1),
            Tail::Prop(key) => {
                let charge = edit(tree, &at.block);
                let block = block_at_mut(tree, &at.block).ok_or_else(|| mismatch("no such block"))?;
                key_delete(&mut block.props, key).map(|()| charge)
            }
            Tail::Type | Tail::Text => unreachable!("the parser refuses these"),
        },
        Component::Move { from, to } => {
            let from_charge = lists(tree, from);
            let list = list_at_mut(tree, from).ok_or_else(|| mismatch("no such block list"))?;
            let index = *from.last().unwrap() as usize;
            if index >= list.len() {
                return Err(mismatch("no such block"));
            }
            let block = list.remove(index);
            let to_charge = lists(tree, to);
            let target = list_at_mut(tree, to).ok_or_else(|| mismatch("no such destination list"))?;
            let index = *to.last().unwrap() as usize;
            if index > target.len() {
                return Err(mismatch("a destination slot past the list's end"));
            }
            target.insert(index, block);
            Ok(from_charge + to_charge)
        }
        Component::Replace { at, value } => match &at.tail {
            Tail::Type => {
                let charge = edit(tree, &at.block);
                let block = block_at_mut(tree, &at.block).ok_or_else(|| mismatch("no such block"))?;
                block.kind = value.str().to_string();
                Ok(charge)
            }
            Tail::Meta(key) => key_replace(&mut tree.meta, key, value.clone()).map(|()| 1),
            Tail::Prop(key) => {
                let charge = edit(tree, &at.block);
                let block = block_at_mut(tree, &at.block).ok_or_else(|| mismatch("no such block"))?;
                key_replace(&mut block.props, key, value.clone()).map(|()| charge)
            }
            _ => unreachable!("the parser refuses these"),
        },
        Component::TextInsert { block, at, text, marks } => {
            let charge = edit(tree, block);
            let block = block_at_mut(tree, block).ok_or_else(|| mismatch("no such block"))?;
            let at = *at as usize;
            if at > block.units.len() {
                return Err(mismatch("an offset past the text's end"));
            }
            let marks = mark_set(marks);
            block.units.splice(at..at, text.iter().map(|ch| Unit { ch: *ch, marks: marks.clone() }));
            Ok(charge)
        }
        Component::TextDelete { block, at, count } => {
            let charge = edit(tree, block);
            let block = block_at_mut(tree, block).ok_or_else(|| mismatch("no such block"))?;
            range(block, *at, *count)?;
            block.units.drain(*at as usize..(*at + *count) as usize);
            Ok(charge)
        }
        Component::Format { block, at, count, mark, add } => {
            let charge = edit(tree, block);
            let block = block_at_mut(tree, block).ok_or_else(|| mismatch("no such block"))?;
            let key: Rc<str> = Rc::from(mark_key(mark).as_str());
            let mark = Rc::new(mark.clone());
            for unit in range(block, *at, *count)? {
                if *add {
                    unit.marks.insert(key.clone(), mark.clone());
                } else {
                    unit.marks.remove(&*key);
                }
            }
            Ok(charge)
        }
    }
}

/// The block at a block path, or `None`.
fn find_block<'a>(tree: &'a Tree, path: &[u64]) -> Option<&'a Block> {
    let (first, rest) = path.split_first()?;
    let mut block = tree.body.get(*first as usize)?;
    for index in rest {
        block = block.children.get(*index as usize)?;
    }
    Some(block)
}

/// What a message's applies have charged so far, at its base and at the
/// head, and the budget the total may not pass; `None` for no budget.
#[derive(Clone, Copy, Debug)]
pub struct Charge {
    pub total: u64,
    pub budget: Option<u64>,
}

impl Charge {
    pub fn unlimited() -> Charge {
        Charge { total: 0, budget: None }
    }
}

/// `apply(tree, op)`: each component in order, then the tree within its
/// caps.
pub fn apply(tree: &Tree, op: &[Component]) -> Result<Tree, OtError> {
    let out = apply_components(tree, op, None)?;
    check_tree(&out)?;
    Ok(out)
}

/// `apply`, adding each component's charge, at least one, to `charge` as it
/// applies; once the total passes the budget, `revision-expired`
/// (docs/ot.md, The server, item 3.11.3).
pub fn apply_charged(tree: &Tree, op: &[Component], charge: &mut Charge) -> Result<Tree, OtError> {
    let out = apply_components(tree, op, Some(charge))?;
    check_tree(&out)?;
    Ok(out)
}

/// `apply` without the tree caps: what a client does with a logged op,
/// which the server already held to them (docs/ot.md, The client, item
/// 10).
pub fn apply_unchecked(tree: &Tree, op: &[Component]) -> Result<Tree, OtError> {
    apply_components(tree, op, None)
}

/// `apply_unchecked`, charged as `apply_charged` is.
pub fn apply_unchecked_charged(tree: &Tree, op: &[Component], charge: &mut Charge) -> Result<Tree, OtError> {
    apply_components(tree, op, Some(charge))
}

/// Each component in order, charged to `charge` if there is one.
fn apply_components(tree: &Tree, op: &[Component], mut charge: Option<&mut Charge>) -> Result<Tree, OtError> {
    let mut out = tree.clone();
    for (i, component) in op.iter().enumerate() {
        let cost = apply_component(&mut out, component, charge.is_some()).map_err(|e| prefixed(i, e))?;
        if let Some(charge) = charge.as_deref_mut() {
            charge.total = charge.total.saturating_add(cost.max(1));
            if charge.budget.is_some_and(|budget| charge.total > budget) {
                let e = error(ErrorKind::RevisionExpired, "the message's apply charge passes the budget");
                return Err(prefixed(i, e));
            }
        }
    }
    Ok(out)
}

// Transform (docs/ot.md, "Transform").

/// Which op the server ordered first. `Left`: this op is earlier, so its
/// insert at a tied position goes first. `Right`: this op is later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    fn flip(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

fn is_prefix(p: &[u64], q: &[u64]) -> bool {
    q.len() >= p.len() && q[..p.len()] == *p
}

/// A node path after the node at `r` is removed: `None` if it was `r` or
/// inside it.
fn node_after_remove(p: &[u64], r: &[u64]) -> Option<Vec<u64>> {
    if is_prefix(r, p) {
        return None;
    }
    let mut p = p.to_vec();
    let n = r.len();
    if p.len() >= n && p[..n - 1] == r[..n - 1] && p[n - 1] > r[n - 1] {
        p[n - 1] -= 1;
    }
    Some(p)
}

/// A node path after a node is inserted at slot `s`: a node at or after the
/// slot in that list moves right.
fn node_after_insert(p: &[u64], s: &[u64]) -> Vec<u64> {
    let mut p = p.to_vec();
    let n = s.len();
    if p.len() >= n && p[..n - 1] == s[..n - 1] && p[n - 1] >= s[n - 1] {
        p[n - 1] += 1;
    }
    p
}

/// A slot after the node at `r` is removed: `None` if the slot's list was
/// inside `r`. A slot at the removed node's own index stays: the next node
/// takes that index.
fn slot_after_remove(s: &[u64], r: &[u64]) -> Option<Vec<u64>> {
    if is_prefix(r, &s[..s.len() - 1]) {
        return None;
    }
    let mut s = s.to_vec();
    let n = r.len();
    if s.len() >= n && s[..n - 1] == r[..n - 1] && s[n - 1] > r[n - 1] {
        s[n - 1] -= 1;
    }
    Some(s)
}

/// A slot after a node is inserted at slot `t`. Two slots in one list at one
/// index tie: the `Left` op's slot stays first.
fn slot_after_insert(s: &[u64], t: &[u64], side: Side) -> Vec<u64> {
    let mut s = s.to_vec();
    let n = t.len();
    if s.len() >= n && s[..n - 1] == t[..n - 1] {
        let same_list = s.len() == n;
        if s[n - 1] > t[n - 1] || (s[n - 1] == t[n - 1] && (!same_list || side == Side::Right)) {
            s[n - 1] += 1;
        }
    }
    s
}

fn follow(p: &[u64], f: &[u64], t: &[u64]) -> Vec<u64> {
    let mut q = t.to_vec();
    q.extend_from_slice(&p[f.len()..]);
    q
}

/// A node path after the move of the node at `f` to slot `t`: a node inside
/// the moved one follows it.
fn node_after_move(p: &[u64], f: &[u64], t: &[u64]) -> Vec<u64> {
    if is_prefix(f, p) {
        return follow(p, f, t);
    }
    node_after_insert(&node_after_remove(p, f).unwrap(), t)
}

/// A slot after the move of the node at `f` to slot `t`: a slot in a list
/// inside the moved node follows it.
fn slot_after_move(s: &[u64], f: &[u64], t: &[u64], side: Side) -> Vec<u64> {
    if is_prefix(f, &s[..s.len() - 1]) {
        return follow(s, f, t);
    }
    slot_after_insert(&slot_after_remove(s, f).unwrap(), t, side)
}

/// What `b` does to block paths: removes a subtree, inserts a block at a
/// slot, moves a subtree, or nothing.
enum Structural<'a> {
    Delete(&'a [u64]),
    Insert(&'a [u64]),
    Move(&'a [u64], &'a [u64]),
    None,
}

fn structural(c: &Component) -> Structural<'_> {
    match c {
        Component::Insert { at: Addr { block, tail: Tail::Node }, .. } => Structural::Insert(block),
        Component::Delete { at: Addr { block, tail: Tail::Node } } => Structural::Delete(block),
        Component::Move { from, to } => Structural::Move(from, to),
        _ => Structural::None,
    }
}

/// The block a component works inside, for a component that is not
/// structural, and its tail.
fn inside(c: &Component) -> Option<(&[u64], Tail)> {
    match c {
        Component::Insert { at, .. } | Component::Delete { at } | Component::Replace { at, .. } => {
            Some((&at.block, at.tail.clone()))
        }
        Component::TextInsert { block, .. }
        | Component::TextDelete { block, .. }
        | Component::Format { block, .. } => Some((block, Tail::Text)),
        Component::Move { .. } => None,
    }
}

fn with_block(c: &Component, block: Vec<u64>) -> Component {
    match c {
        Component::Insert { at, value } => {
            Component::Insert { at: Addr { block, tail: at.tail.clone() }, value: value.clone() }
        }
        Component::Delete { at } => Component::Delete { at: Addr { block, tail: at.tail.clone() } },
        Component::Replace { at, value } => {
            Component::Replace { at: Addr { block, tail: at.tail.clone() }, value: value.clone() }
        }
        Component::TextInsert { at, text, marks, .. } => {
            Component::TextInsert { block, at: *at, text: text.clone(), marks: marks.clone() }
        }
        Component::TextDelete { at, count, .. } => Component::TextDelete { block, at: *at, count: *count },
        Component::Format { at, count, mark, add, .. } => {
            Component::Format { block, at: *at, count: *count, mark: mark.clone(), add: *add }
        }
        Component::Move { .. } => unreachable!(),
    }
}

/// Two ops on one key of one object: an insert, a delete or a replace. The
/// later op's value stands; a delete stands over a replace.
fn key_pair(a: &Component, b: &Component, side: Side) -> Vec<Component> {
    let later = side == Side::Right;
    match (a, b) {
        (Component::Insert { at, value: Value::Opaque(v) }, Component::Insert { .. }) => {
            if later {
                vec![Component::Replace { at: at.clone(), value: v.clone() }]
            } else {
                Vec::new()
            }
        }
        (Component::Replace { .. }, Component::Replace { .. }) => {
            if later {
                vec![a.clone()]
            } else {
                Vec::new()
            }
        }
        (Component::Delete { .. }, Component::Delete { .. }) => Vec::new(),
        (Component::Delete { .. }, Component::Replace { .. }) => vec![a.clone()],
        (Component::Replace { .. }, Component::Delete { .. }) => Vec::new(),
        // An insert never meets a delete or a replace of one key: one needs
        // the key absent, the other present. Such a pair applies to no one
        // state; the op is kept as it is.
        _ => vec![a.clone()],
    }
}

/// A text component's range: its offset, its length, and whether it
/// inserts units.
fn text_span(c: &Component) -> Option<(u64, u64, bool)> {
    match c {
        Component::TextInsert { at, text, .. } => Some((*at, text.len() as u64, true)),
        Component::TextDelete { at, count, .. } | Component::Format { at, count, .. } => {
            Some((*at, *count, false))
        }
        _ => None,
    }
}

/// `c`, a ranged text component, over `[at, at + count)` instead.
fn with_range(c: &Component, at: u64, count: u64) -> Component {
    match c {
        Component::TextInsert { block, text, marks, .. } => {
            Component::TextInsert { block: block.clone(), at, text: text.clone(), marks: marks.clone() }
        }
        Component::TextDelete { block, .. } => Component::TextDelete { block: block.clone(), at, count },
        Component::Format { block, mark, add, .. } => {
            Component::Format { block: block.clone(), at, count, mark: mark.clone(), add: *add }
        }
        _ => unreachable!(),
    }
}

/// The position `x` after a delete of `n` units at `at`: a position inside
/// the range collapses to `at`.
fn after_delete(x: u64, at: u64, n: u64) -> u64 {
    if x <= at {
        x
    } else if x >= at + n {
        x - n
    } else {
        at
    }
}

/// Two components inside one block, neither structural.
fn same_block_pair(a: &Component, b: &Component, side: Side) -> Vec<Component> {
    let (_, tail_a) = inside(a).unwrap();
    let (_, tail_b) = inside(b).unwrap();
    match (&tail_a, &tail_b) {
        (Tail::Text, Tail::Text) => text_pair(a, b, side),
        (Tail::Type, Tail::Type) => {
            if side == Side::Right {
                vec![a.clone()]
            } else {
                Vec::new()
            }
        }
        (Tail::Prop(x), Tail::Prop(y)) | (Tail::Meta(x), Tail::Meta(y)) if x == y => key_pair(a, b, side),
        _ => vec![a.clone()],
    }
}

/// Two text components in one block (docs/ot.md, Transform, text). An
/// insert moves the units after it; a delete removes units; a format
/// changes the marks of existing units and moves nothing.
fn text_pair(a: &Component, b: &Component, side: Side) -> Vec<Component> {
    let (p, n, a_insert) = text_span(a).unwrap();
    let (q, m, b_insert) = text_span(b).unwrap();
    let a_format = matches!(a, Component::Format { .. });
    let b_format = matches!(b, Component::Format { .. });
    if b_format {
        if let (Component::Format { mark: x, add: add_a, .. }, Component::Format { mark: y, add: add_b, .. }) =
            (a, b)
            && mark_key(x) == mark_key(y)
            && add_a != add_b
            && side == Side::Left
        {
            // One mark set and unset over overlapping units: the later op
            // stands, so the earlier one keeps only the units outside the
            // overlap.
            let mut out = Vec::new();
            if p < q {
                out.push(with_range(a, p, q.min(p + n) - p));
            }
            if p + n > q + m {
                let start = (q + m).max(p);
                out.push(with_range(a, start, p + n - start));
            }
            return out;
        }
        return vec![a.clone()];
    }
    match (a_insert, b_insert) {
        (true, true) => {
            let at = if p < q || (p == q && side == Side::Left) { p } else { p + m };
            vec![with_range(a, at, n)]
        }
        (true, false) => vec![with_range(a, after_delete(p, q, m), n)],
        (false, true) => {
            if q <= p {
                vec![with_range(a, p + m, n)]
            } else if q >= p + n {
                vec![a.clone()]
            } else {
                // The insert lands inside the range: the range splits around
                // it, and the inserted units keep the marks they came with.
                let first = q - p;
                let second_at = if a_format { q + m } else { p + m };
                vec![with_range(a, p, first), with_range(a, second_at, n - first)]
            }
        }
        (false, false) => {
            let lo = after_delete(p, q, m);
            let hi = after_delete(p + n, q, m);
            if hi > lo { vec![with_range(a, lo, hi - lo)] } else { Vec::new() }
        }
    }
}

/// The work the transform does while `measure_transform` runs: each
/// component taken past one component, and the canonical bytes of the
/// components it copies (a component it only reads past is not copied, and
/// its payload is not read). The budget test compares it with a step's
/// charge (docs/ot.md, The server, item 3.11.1.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransformWork {
    pub pairs: u64,
    pub bytes: u64,
}

impl TransformWork {
    /// The work in steps: one for each pair, and one for each 1,024 bytes
    /// copied.
    pub fn steps(&self) -> u64 {
        self.pairs + self.bytes / 1024
    }
}

thread_local! {
    static WORK: std::cell::Cell<Option<TransformWork>> = const { std::cell::Cell::new(None) };
}

/// Counts `pairs` pairs and the bytes of `components`, while a measure runs.
fn count_work<'a>(pairs: u64, components: impl IntoIterator<Item = &'a Component>) {
    WORK.with(|work| {
        if let Some(mut w) = work.get() {
            w.pairs += pairs;
            w.bytes += components.into_iter().map(|c| component_bytes(c) as u64).sum::<u64>();
            work.set(Some(w));
        }
    });
}

/// Runs `f` and returns the transform work it did.
pub fn measure_transform<R>(f: impl FnOnce() -> R) -> (R, TransformWork) {
    WORK.with(|w| w.set(Some(TransformWork::default())));
    let result = f();
    let work = WORK.with(|w| w.take()).unwrap_or_default();
    (result, work)
}

/// `transform_component(a, b, side)`: `a` rewritten to apply after `b`,
/// where both apply to one tree. The result is zero, one or two
/// components (docs/ot.md, Transform).
pub fn transform_component(a: &Component, b: &Component, side: Side) -> Vec<Component> {
    count_work(1, [a]);
    match a {
        Component::Move { from: f, to: t } => transform_move(f, t, b, side),
        Component::Delete { at: Addr { block: d, tail: Tail::Node } } => transform_delete(d, b),
        Component::Insert { at: Addr { block: s, tail: Tail::Node }, value } => {
            let slot = match structural(b) {
                Structural::Delete(r) => slot_after_remove(s, r),
                Structural::Insert(t) => Some(slot_after_insert(s, t, side)),
                Structural::Move(g, u) => Some(slot_after_move(s, g, u, side)),
                Structural::None => Some(s.clone()),
            };
            match slot {
                Some(block) => {
                    vec![Component::Insert { at: Addr { block, tail: Tail::Node }, value: value.clone() }]
                }
                None => Vec::new(),
            }
        }
        _ => {
            let (x, _) = inside(a).unwrap();
            match structural(b) {
                Structural::Delete(r) => match node_after_remove(x, r) {
                    Some(block) => vec![with_block(a, block)],
                    None => Vec::new(),
                },
                Structural::Insert(t) => vec![with_block(a, node_after_insert(x, t))],
                Structural::Move(g, u) => vec![with_block(a, node_after_move(x, g, u))],
                Structural::None => {
                    let (y, _) = inside(b).unwrap();
                    if x == y { same_block_pair(a, b, side) } else { vec![a.clone()] }
                }
            }
        }
    }
}

/// A delete of the subtree at `d`, against `b`. A delete wins: a node moved
/// out of the subtree is deleted where it landed.
fn transform_delete(d: &[u64], b: &Component) -> Vec<Component> {
    let delete = |block: Vec<u64>| Component::Delete { at: Addr { block, tail: Tail::Node } };
    match structural(b) {
        Structural::Delete(r) => node_after_remove(d, r).map(delete).into_iter().collect(),
        Structural::Insert(t) => vec![delete(node_after_insert(d, t))],
        Structural::Move(g, u) => {
            if is_prefix(g, d) {
                vec![delete(follow(d, g, u))]
            } else if is_prefix(d, g) {
                // `b` moves a node out of the subtree, or within it.
                if is_prefix(d, &u[..u.len() - 1]) {
                    vec![delete(d.to_vec())]
                } else {
                    vec![delete(u.to_vec()), delete(d.to_vec())]
                }
            } else {
                vec![delete(node_after_move(d, g, u))]
            }
        }
        Structural::None => vec![delete(d.to_vec())],
    }
}

/// A move of the node at `f` to slot `t` (a slot in the tree without the
/// node), against `b`.
fn transform_move(f: &[u64], t: &[u64], b: &Component, side: Side) -> Vec<Component> {
    let mv = |from: Vec<u64>, to: Vec<u64>| {
        if from == to { Vec::new() } else { vec![Component::Move { from, to }] }
    };
    match structural(b) {
        Structural::Delete(r) => {
            let Some(f2) = node_after_remove(f, r) else {
                return Vec::new();
            };
            if is_prefix(f, r) {
                return mv(f2, t.to_vec());
            }
            // The deleted node, in the tree without the moved one.
            let r2 = node_after_remove(r, f).unwrap();
            match slot_after_remove(t, &r2) {
                Some(t2) => mv(f2, t2),
                // The destination is inside the deleted subtree: the moved
                // node dies with it.
                None => vec![Component::Delete { at: Addr { block: f2, tail: Tail::Node } }],
            }
        }
        Structural::Insert(s) => {
            let f2 = node_after_insert(f, s);
            let t2 = match slot_after_remove(s, f) {
                Some(s2) => slot_after_insert(t, &s2, side),
                None => t.to_vec(),
            };
            mv(f2, t2)
        }
        Structural::Move(g, u) => {
            if f == g {
                // Two moves of one node: the later one stands.
                return if side == Side::Right { mv(u.to_vec(), t.to_vec()) } else { Vec::new() };
            }
            if is_prefix(g, f) {
                // `b` moves an ancestor of the node: the node follows it, and
                // so does a destination inside that ancestor.
                return mv(node_after_move(f, g, u), slot_after_move(t, g, u, side));
            }
            if is_prefix(f, g) {
                // `b` moves a node from inside the moved node.
                let f2 = node_after_insert(f, u);
                let t2 = match slot_after_remove(u, f) {
                    Some(u2) => slot_after_insert(t, &u2, side),
                    None => t.to_vec(),
                };
                return mv(f2, t2);
            }
            let f2 = node_after_move(f, g, u);
            // `b`'s node and destination, in the tree without the moved node.
            let g2 = node_after_remove(g, f).unwrap();
            let f_in_b = node_after_remove(f, g).unwrap();
            match slot_after_remove(u, &f_in_b) {
                Some(u2) => mv(f2, slot_after_move(t, &g2, &u2, side)),
                None => match slot_after_remove(t, &g2) {
                    // `b` moves its node into ours: to us it is a removal.
                    Some(t2) => mv(f2, t2),
                    // And ours goes into `b`'s: a cycle. The later move is a
                    // no-op; the earlier one first undoes the later.
                    None => {
                        if side == Side::Right {
                            Vec::new()
                        } else {
                            vec![
                                Component::Move { from: u.to_vec(), to: g.to_vec() },
                                Component::Move { from: f.to_vec(), to: t.to_vec() },
                            ]
                        }
                    }
                },
            }
        }
        Structural::None => mv(f.to_vec(), t.to_vec()),
    }
}

/// `xs`, a run of components, against one component `c`: `xs` after `c`,
/// and `c` after `xs`.
fn transform_run(xs: &[Component], c: &Component, side: Side) -> (Vec<Component>, Vec<Component>) {
    if xs.len() == 1 {
        return (transform_component(&xs[0], c, side), transform_component(c, &xs[0], side.flip()));
    }
    let mut out = Vec::new();
    count_work(0, [c]);
    let mut cs = vec![c.clone()];
    for x in xs {
        count_work(0, [x]);
        let mut parts = vec![x.clone()];
        let mut next = Vec::new();
        for c1 in &cs {
            let (p, c2) = transform_run(&parts, c1, side);
            parts = p;
            next.extend(c2);
        }
        cs = next;
        out.extend(parts);
    }
    (out, cs)
}

/// `transform(a, b, side)`: `a` rewritten to apply after `b`, where both
/// apply to one tree. `a` is transformed past each component of `b` in
/// turn.
pub fn transform(a: &[Component], b: &[Component], side: Side) -> Op {
    count_work(0, a);
    let mut a: Op = a.to_vec();
    for c in b {
        a = transform_run(&a, c, side).0;
    }
    a
}

/// An op's weight in the transform budget, in a step against `other`
/// (docs/ot.md, The server, item 3.11.1.1). A component weighs its size
/// times its pieces:
/// 1. size: a block insert or delete weighs the indexes of its path, and a
///    move the indexes of both its paths, since a transform rewrites every
///    path past them; any other component one. Each full 1,024 bytes of the
///    component's canonical JSON adds one, since the step copies it.
/// 2. pieces: one, plus the most a split in this step can add. A text
///    delete gains one for each text insert of `other`; a format one for
///    each text insert of `other` and, for each format of `other`, one plus
///    the text inserts of `op`; each at most its count less one. A block
///    delete gains, for each move of `other`, one plus the moves of `op`; a
///    move one for each move of `other`.
///
/// The op weighs the sum, at least one, so that an op of no components
/// still counts.
pub fn op_weight(op: &[Component], other: &[Component]) -> u64 {
    let tally = |op: &[Component], f: fn(&Component) -> bool| op.iter().filter(|c| f(c)).count() as u64;
    let is_insert = |c: &Component| matches!(c, Component::TextInsert { .. });
    let is_format = |c: &Component| matches!(c, Component::Format { .. });
    let is_move = |c: &Component| matches!(c, Component::Move { .. });
    let (inserts, other_inserts) = (tally(op, is_insert), tally(other, is_insert));
    let other_formats = tally(other, is_format);
    let (moves, other_moves) = (tally(op, is_move), tally(other, is_move));
    let component = |c: &Component| -> u64 {
        let (paths, gain) = match c {
            Component::Insert { at: Addr { block, tail: Tail::Node }, .. } => {
                ((block.len() as u64).max(1), 0)
            }
            Component::Delete { at: Addr { block, tail: Tail::Node } } => {
                ((block.len() as u64).max(1), other_moves.saturating_mul(moves + 1))
            }
            Component::Move { from, to } => ((from.len() + to.len()) as u64, other_moves),
            Component::TextDelete { count, .. } => (1, other_inserts.min(count - 1)),
            Component::Format { count, .. } => {
                let gain = other_inserts.saturating_add(other_formats.saturating_mul(inserts + 1));
                (1, gain.min(count - 1))
            }
            _ => (1, 0),
        };
        let size = paths + (component_bytes(c) / 1024) as u64;
        size.saturating_mul(gain + 1)
    };
    op.iter().fold(0u64, |sum, c| sum.saturating_add(component(c))).max(1)
}

/// A transform step's cost in the budget (docs/ot.md, The server, item
/// 3.11.1): the product of the weights of the incoming op `c` and the
/// logged op `s`, each against the other.
pub fn step_cost(c: &[Component], s: &[Component]) -> u64 {
    op_weight(c, s).saturating_mul(op_weight(s, c))
}

/// TP1 for two ops on one tree, where the server ordered `first` before
/// `second`: `first` then `second'` equals `second` then `first'`.
pub fn check_tp1(tree: &Tree, first: &[Component], second: &[Component]) -> Result<(), String> {
    let one = apply(&apply(tree, first).map_err(|e| e.to_string())?, &transform(second, first, Side::Right));
    let two = apply(&apply(tree, second).map_err(|e| e.to_string())?, &transform(first, second, Side::Left));
    match (one, two) {
        (Ok(one), Ok(two)) if one == two => Ok(()),
        // Both orders refuse the same way, such as two inserts of one block
        // id: the server refuses the later op, whichever it is.
        (Err(one), Err(two)) if one.kind == two.kind => Ok(()),
        (one, two) => Err(format!(
            "TP1 fails on {} for {} then {}: {} against {}",
            jcs(&tree_json(tree)),
            op_json(first),
            op_json(second),
            one.map_or_else(|e| e.to_string(), |t| jcs(&tree_json(&t))),
            two.map_or_else(|e| e.to_string(), |t| jcs(&tree_json(&t))),
        )),
    }
}

/// TP1 as a client meets it: without the tree caps, since a client's tree
/// may already be past them with its pending ops (docs/ot.md, The client,
/// item 10).
pub fn check_tp1_logged(tree: &Tree, first: &[Component], second: &[Component]) -> Result<(), String> {
    let one = apply_unchecked(tree, first)
        .and_then(|t| apply_unchecked(&t, &transform(second, first, Side::Right)))
        .map_err(|e| e.to_string())?;
    let two = apply_unchecked(tree, second)
        .and_then(|t| apply_unchecked(&t, &transform(first, second, Side::Left)))
        .map_err(|e| e.to_string())?;
    if one == two {
        return Ok(());
    }
    Err(format!(
        "TP1 fails on {} for {} then {}: {} against {}",
        jcs(&tree_json(tree)),
        op_json(first),
        op_json(second),
        jcs(&tree_json(&one)),
        jcs(&tree_json(&two)),
    ))
}

// The Markdown projection (docs/ot.md, "The Markdown projection").

fn escape_attribute(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The props as tag attributes, in key order. A block's `id` is left out;
/// a mark's `id`, such as a comment's, is kept.
fn attributes(props: &BTreeMap<String, Json>, skip_id: bool) -> String {
    let mut out = String::new();
    for (key, value) in props {
        if skip_id && key == "id" {
            continue;
        }
        let text = match value {
            Json::String(s) => s.clone(),
            other => jcs(other),
        };
        out.push_str(&format!(" {key}=\"{}\"", escape_attribute(&text)));
    }
    out
}

fn escape_prose(c: char, out: &mut String) {
    if "\\*_`[]<>~#".contains(c) {
        out.push('\\');
    }
    out.push(c);
}

/// A run that stands for an inline atom: one unit wide, over U+FFFC.
fn is_atom(run: &Run, units: &[Unit]) -> bool {
    run.to == run.from + 1 && units[run.from].ch == ATOM
}

/// A mark's delimiters; a code span's are `code_span`'s.
fn delimiters(mark: &Mark) -> (String, String) {
    match mark.kind.as_str() {
        "bold" => ("**".into(), "**".into()),
        "italic" => ("*".into(), "*".into()),
        "strike" => ("~~".into(), "~~".into()),
        "link" => {
            let href = match mark.props.get("href") {
                Some(Json::String(s)) => s.clone(),
                _ => String::new(),
            };
            ("[".into(), format!("]({href})"))
        }
        other => (format!("<{other}{}>", attributes(&mark.props, false)), format!("</{other}>")),
    }
}

/// A code span around `inner`, the text written inside it (CommonMark 0.31,
/// 6.1): a fence of one backtick more than the longest backtick run in
/// `inner`, so no run inside closes it; and one space inside each fence
/// when `inner` starts or ends with a backtick, or starts and ends with a
/// space and is not all spaces, as a reader takes one space off each side.
fn code_span(inner: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in inner.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let edge = inner.starts_with('`') || inner.ends_with('`');
    let spaced = inner.starts_with(' ') && inner.ends_with(' ') && inner.chars().any(|c| c != ' ');
    if edge || spaced { format!("{fence} {inner} {fence}") } else { format!("{fence}{inner}{fence}") }
}

/// Close run `i` of `ranges` on `out`: a code span wraps what it holds,
/// and the text before it comes back off `before_code`.
fn close_run(ranges: &[&Run], i: usize, out: &mut String, before_code: &mut Vec<String>) {
    if ranges[i].mark.kind == "code" {
        let inner = std::mem::take(out);
        *out = before_code.pop().unwrap_or_default();
        out.push_str(&code_span(&inner));
    } else {
        out.push_str(&delimiters(&ranges[i].mark).1);
    }
}

/// A block's text with its marks. The text is cut at every run edge. The
/// runs that cover a piece are ordered by start, then by longer first, then
/// by mark key, and kept as a stack: at each piece, runs that no longer
/// cover it are closed, innermost first, and runs that newly cover it are
/// opened. An atom is written as an empty tag in place of its unit. A code
/// span's text is written as it is, since a reader keeps a backslash there,
/// and its fence is chosen when it closes, from what it holds (`code_span`).
fn inline(block: &Block) -> String {
    let units = &block.units;
    let all = runs(units);
    let atoms: Vec<&Run> = all.iter().filter(|r| is_atom(r, units)).collect();
    let mut ranges: Vec<&Run> = all.iter().filter(|r| !is_atom(r, units)).collect();
    ranges.sort_by_key(|r| (r.from, usize::MAX - r.to, mark_key(&r.mark)));
    let mut edges: BTreeSet<usize> = BTreeSet::from([0, units.len()]);
    for run in &all {
        edges.insert(run.from);
        edges.insert(run.to);
    }
    let edges: Vec<usize> = edges.into_iter().collect();
    let mut out = String::new();
    let mut open: Vec<usize> = Vec::new();
    // The text written before each open code span.
    let mut before_code: Vec<String> = Vec::new();
    for pair in edges.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let covering: Vec<usize> =
            ranges.iter().enumerate().filter(|(_, r)| r.from <= from && to <= r.to).map(|(i, _)| i).collect();
        let shared = open.iter().zip(&covering).take_while(|(a, b)| a == b).count();
        while open.len() > shared {
            let i = open.pop().unwrap();
            close_run(&ranges, i, &mut out, &mut before_code);
        }
        for i in &covering[shared..] {
            if ranges[*i].mark.kind == "code" {
                before_code.push(std::mem::take(&mut out));
            } else {
                out.push_str(&delimiters(&ranges[*i].mark).0);
            }
            open.push(*i);
        }
        if let Some(atom) = atoms.iter().find(|a| a.from == from) {
            out.push_str(&format!("<{}{}/>", atom.mark.kind, attributes(&atom.mark.props, false)));
        } else if !before_code.is_empty() {
            out.extend(units[from..to].iter().map(|u| u.ch));
        } else {
            for unit in &units[from..to] {
                escape_prose(unit.ch, &mut out);
            }
        }
    }
    while let Some(i) = open.pop() {
        close_run(&ranges, i, &mut out, &mut before_code);
    }
    out
}

fn indent(text: &str, prefix: &str) -> String {
    text.lines()
        .map(|line| if line.is_empty() { line.to_string() } else { format!("{prefix}{line}") })
        .collect::<Vec<_>>()
        .join("\n")
}

fn blocks_markdown(blocks: &[Block]) -> String {
    blocks.iter().map(block_markdown).collect::<Vec<_>>().join("\n\n")
}

fn block_markdown(block: &Block) -> String {
    let children = blocks_markdown(&block.children);
    let with_children = |own: String, prefix: &str| {
        if children.is_empty() { own } else { format!("{own}\n\n{}", indent(&children, prefix)) }
    };
    match block.kind.as_str() {
        "paragraph" => with_children(inline(block), ""),
        "heading" => {
            let level = match block.props.get("level") {
                Some(Json::Number(n)) => n.parse::<usize>().unwrap_or(1).clamp(1, 6),
                _ => 1,
            };
            with_children(format!("{} {}", "#".repeat(level), inline(block)), "")
        }
        "code" => {
            let lang = match block.props.get("lang") {
                Some(Json::String(s)) => s.clone(),
                _ => String::new(),
            };
            with_children(format!("```{lang}\n{}\n```", block.text()), "")
        }
        "quote" => {
            let own = format!("> {}", inline(block));
            if children.is_empty() { own } else { format!("{own}\n>\n{}", indent(&children, "> ")) }
        }
        "bullet" => with_children(format!("- {}", inline(block)), "  "),
        "numbered" => with_children(format!("1. {}", inline(block)), "   "),
        "divider" => "---".to_string(),
        other => {
            let open = format!("<{other}{}>", attributes(&block.props, true));
            let mut body = inline(block);
            if !children.is_empty() {
                if !body.is_empty() {
                    body.push_str("\n\n");
                }
                body.push_str(&children);
            }
            if body.is_empty() { format!("{open}</{other}>") } else { format!("{open}\n{body}\n</{other}>") }
        }
    }
}

/// The one-way Markdown export of a tree: the front matter as JSON lines
/// between `---` fences, then the body blocks separated by blank lines.
pub fn markdown(tree: &Tree) -> String {
    let mut out = String::new();
    if !tree.meta.is_empty() {
        out.push_str("---\n");
        for (key, value) in &tree.meta {
            out.push_str(&format!("{key}: {}\n", jcs(value)));
        }
        out.push_str("---\n\n");
    }
    out.push_str(&blocks_markdown(&tree.body));
    if !tree.body.is_empty() {
        out.push('\n');
    }
    out
}

// Canonical bytes and hashes (docs/ot.md, "Canonical bytes").

pub const GENESIS_PREFIX: &str = "foundry-ot-genesis-v1\n";
pub const OP_PREFIX: &str = "foundry-ot-op-v1\n";
pub const ENTRY_PREFIX: &str = "foundry-ot-entry-v1\n";
pub const HEAD_PREFIX: &str = "foundry-ot-head-v1\n";
pub const MESSAGE_PREFIX: &str = "foundry-ot-message-v1\n";
pub const ROTATE_PREFIX: &str = "foundry-ot-rotate-v1\n";

/// The prefix, then the value's RFC 8785 JCS text, as bytes.
pub fn canonical_bytes(prefix: &str, value: &Json) -> Vec<u8> {
    let mut bytes = prefix.as_bytes().to_vec();
    bytes.extend_from_slice(jcs(value).as_bytes());
    bytes
}

/// Lowercase hex of the SHA-256 of the canonical bytes.
pub fn digest(prefix: &str, value: &Json) -> String {
    hex(&sha256(&canonical_bytes(prefix, value)))
}

/// The head of revision 0: it binds the note, its first server key and its
/// initial tree.
pub fn genesis_head(doc: &str, server_key: &str, tree: &Tree) -> String {
    digest(
        GENESIS_PREFIX,
        &object(vec![("doc", string(doc)), ("server_key", string(server_key)), ("tree", tree_json(tree))]),
    )
}

/// What an author signs for one op: docs/ot.md, "Messages". `prov` is the
/// op's optional provenance, an object this crate carries and gives no
/// meaning (item 2.10); a body without it has the nine fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub after: Option<String>,
    pub author: String,
    pub base: u64,
    pub base_head: String,
    pub batch_size: u64,
    pub doc: String,
    pub id: String,
    pub op: Op,
    pub prov: Option<Json>,
    pub time: u64,
}

pub fn body_json(body: &Body) -> Json {
    let mut members = vec![
        ("after", body.after.as_deref().map_or(Json::Null, string)),
        ("author", string(&body.author)),
        ("base", number(body.base)),
        ("base_head", string(&body.base_head)),
        ("batch_size", number(body.batch_size)),
        ("doc", string(&body.doc)),
        ("id", string(&body.id)),
        ("op", op_json(&body.op)),
    ];
    if let Some(prov) = &body.prov {
        members.push(("prov", prov.clone()));
    }
    members.push(("time", number(body.time)));
    object(members)
}

/// Whether every number in `json` is a count: digits only, from 0 to
/// 2^53 - 1, as the canonical bytes allow (Canonical bytes, item 1.2).
fn counts_only(json: &Json) -> bool {
    match json {
        Json::Number(text) => count(text).is_some(),
        Json::List(items) => items.iter().all(counts_only),
        Json::Object(members) => members.iter().all(|(_, value)| counts_only(value)),
        Json::Null | Json::Bool(_) | Json::String(_) => true,
    }
}

/// An op body's `prov` (The wire reader, item 2.4.9): an object of 1 to
/// `MAX_PROV_KEYS` members, no value more than `MAX_PROV_DEPTH` below it,
/// every number in it a count, its JCS text at most `MAX_PROV_BYTES`; else
/// `bad-prov`. The crate reads nothing else in it. On the wire, the message's
/// depth check comes first, so the depth check here guards a client's edit,
/// and a side's `signed` body in a shared author `ForkProof`, whose cap is
/// one level deeper (`MAX_PROOF_DEPTH`).
pub fn check_prov(prov: &Json) -> Result<(), OtError> {
    let bad = |why: String| Err(error(ErrorKind::BadProv, why));
    let Json::Object(members) = prov else {
        return bad("prov is an object".to_string());
    };
    if members.is_empty() {
        return bad("prov has no members; a body with no prov leaves the field out".to_string());
    }
    if members.len() > MAX_PROV_KEYS {
        return bad(format!("prov has {} members; the limit is {MAX_PROV_KEYS}", members.len()));
    }
    if json_depth(prov) > MAX_PROV_DEPTH {
        return bad(format!("prov nests deeper than {MAX_PROV_DEPTH}"));
    }
    if !counts_only(prov) {
        return bad("a number in prov is not an integer from 0 to 2^53 - 1".to_string());
    }
    let size = jcs(prov).len();
    if size > MAX_PROV_BYTES {
        return bad(format!("prov is {size} bytes; the limit is {MAX_PROV_BYTES}"));
    }
    Ok(())
}

/// The SHA-256 of a body's canonical bytes, `foundry-ot-op-v1\n` included:
/// what the next op of its batch names as `after`.
pub fn body_digest(body: &Body) -> String {
    digest(OP_PREFIX, &body_json(body))
}

/// The hashed part of a log entry.
pub fn entry_json(body: &Body, op: &Op, prev: &str, revision: u64) -> Json {
    object(vec![
        ("body", body_json(body)),
        ("op", op_json(op)),
        ("prev", string(prev)),
        ("revision", number(revision)),
    ])
}

pub fn entry_hash(body: &Body, op: &Op, prev: &str, revision: u64) -> String {
    digest(ENTRY_PREFIX, &entry_json(body, op, prev, revision))
}

/// One op of a batch: its id, the op, its `prov` if it has one, the
/// client's clock when the edit was made, and whether its signature
/// verifies.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchOp {
    pub id: String,
    pub op: Op,
    pub prov: Option<Json>,
    pub time: u64,
    /// Whether the op's signature verifies under the key bound to the
    /// author. This crate has no Ed25519, so the flag stands in for the
    /// check a host signer performs (docs/ot.md, "Signing").
    pub sig_valid: bool,
}

/// A message: a batch of one or more signed ops that share an author, a
/// note, a base and a base head. The first op applies to the tree at
/// `base`; each later one applies after the one before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub author: String,
    pub base: u64,
    pub base_head: String,
    pub doc: String,
    pub ops: Vec<BatchOp>,
}

impl Message {
    pub fn ids(&self) -> Vec<String> {
        self.ops.iter().map(|b| b.id.clone()).collect()
    }

    /// The keys under which the server records ids: (author, id).
    pub fn keys(&self) -> Vec<(String, String)> {
        self.ops.iter().map(|b| (self.author.clone(), b.id.clone())).collect()
    }

    /// The signed body of each op. `after` is the SHA-256 of the previous
    /// op's canonical body bytes, or `None` for the first.
    pub fn bodies(&self) -> Vec<Body> {
        let mut out: Vec<Body> = Vec::new();
        for b in &self.ops {
            let after = out.last().map(body_digest);
            out.push(Body {
                after,
                author: self.author.clone(),
                base: self.base,
                base_head: self.base_head.clone(),
                batch_size: self.ops.len() as u64,
                doc: self.doc.clone(),
                id: b.id.clone(),
                op: b.op.clone(),
                prov: b.prov.clone(),
                time: b.time,
            });
        }
        out
    }

    /// The SHA-256 of `{"ops": [body, ...]}`, signatures left out: what the
    /// server keeps of a refused message.
    pub fn digest(&self) -> String {
        digest(
            MESSAGE_PREFIX,
            &object(vec![("ops", Json::List(self.bodies().iter().map(body_json).collect()))]),
        )
    }

    /// The wire form: `{"ops": [{"body", "replica_key", "sig"}]}`, with the
    /// signature modeled as `"valid"` or `"invalid"`.
    pub fn wire(&self, replica_key: &str) -> Json {
        let ops = self
            .bodies()
            .iter()
            .zip(&self.ops)
            .map(|(body, b)| {
                object(vec![
                    ("body", body_json(body)),
                    ("replica_key", string(replica_key)),
                    ("sig", string(if b.sig_valid { "valid" } else { "invalid" })),
                ])
            })
            .collect();
        object(vec![("ops", Json::List(ops))])
    }
}

/// The wire reader (docs/ot.md, "The wire reader"): a message's bytes are
/// capped before they are parsed, each op's body is capped, and each field
/// is checked at the boundary.
pub fn read_message(text: &str) -> Result<Message, OtError> {
    let unreadable = |why: &str| error(ErrorKind::Unreadable, why.to_string());
    if text.len() > MAX_MESSAGE_BYTES {
        return Err(unreadable("the message is over 1 MiB"));
    }
    let json = super::json::parse(text).map_err(|_| unreadable("the message is not JSON"))?;
    let Json::Object(members) = &json else {
        return Err(unreadable("a message is an object"));
    };
    if sorted_keys(members) != ["ops"] {
        return Err(unreadable("a message has one member, ops"));
    }
    let Json::List(items) = &members[0].1 else {
        return Err(unreadable("ops is a list"));
    };
    if items.is_empty() {
        return Err(error(ErrorKind::EmptyBatch, "a batch with no ops"));
    }
    if items.len() > MAX_BATCH_OPS {
        return Err(error(ErrorKind::BatchTooLarge, format!("more than {MAX_BATCH_OPS} ops")));
    }
    let mut bodies: Vec<(Body, bool)> = Vec::new();
    for item in items {
        let signed = read_signed_op(item)?;
        bodies.push((signed.body, signed.sig_valid));
    }
    let first = &bodies[0].0;
    for (k, (body, _)) in bodies.iter().enumerate() {
        let shared = body.author == first.author
            && body.base == first.base
            && body.base_head == first.base_head
            && body.doc == first.doc
            && body.batch_size == bodies.len() as u64;
        let after = if k == 0 { None } else { Some(body_digest(&bodies[k - 1].0)) };
        if !shared || body.after != after {
            return Err(unreadable("the ops do not form one whole batch"));
        }
    }
    Ok(Message {
        author: first.author.clone(),
        base: first.base,
        base_head: first.base_head.clone(),
        doc: first.doc.clone(),
        ops: bodies
            .into_iter()
            .map(|(b, sig_valid)| BatchOp { id: b.id, op: b.op, prov: b.prov, time: b.time, sig_valid })
            .collect(),
    })
}

/// One signed op as the wire carries it: `{"body", "replica_key", "sig"}`.
#[derive(Clone, Debug, PartialEq)]
pub struct SignedOp {
    pub body: Body,
    pub replica_key: String,
    pub sig_valid: bool,
}

pub fn signed_op_json(signed: &SignedOp) -> Json {
    object(vec![
        ("body", body_json(&signed.body)),
        ("replica_key", string(&signed.replica_key)),
        ("sig", string(if signed.sig_valid { "valid" } else { "invalid" })),
    ])
}

/// Reads one signed op by the checks of The wire reader, item 2.4. The
/// batch checks of item 2.5 are the caller's.
pub fn read_signed_op(item: &Json) -> Result<SignedOp, OtError> {
    let unreadable = |why: &str| error(ErrorKind::Unreadable, why.to_string());
    let Json::Object(signed) = item else {
        return Err(unreadable("a signed op is an object"));
    };
    if sorted_keys(signed) != ["body", "replica_key", "sig"] {
        return Err(unreadable("a signed op is {body, replica_key, sig}"));
    }
    let field = |key: &str| member(signed, key);
    let sig_valid = match field("sig") {
        Json::String(s) if s == "valid" => true,
        Json::String(s) if s == "invalid" => false,
        _ => return Err(unreadable("sig is valid or invalid")),
    };
    let replica_key = match field("replica_key") {
        Json::String(k) if valid_hex(k) => k.clone(),
        _ => return Err(unreadable("replica_key is 64 lowercase hex digits")),
    };
    Ok(SignedOp { body: read_body(field("body"))?, replica_key, sig_valid })
}

/// Reads one op body by the checks of The wire reader, items 2.4.2 to 2.4.9.
pub fn read_body(body: &Json) -> Result<Body, OtError> {
    let unreadable = |why: &str| error(ErrorKind::Unreadable, why.to_string());
    if canonical_bytes(OP_PREFIX, body).len() > MAX_BODY_BYTES {
        return Err(unreadable("an op body is over 256 KiB"));
    }
    let Json::Object(fields) = body else {
        return Err(unreadable("a body is an object"));
    };
    let want = ["after", "author", "base", "base_head", "batch_size", "doc", "id", "op", "time"];
    let with_prov = ["after", "author", "base", "base_head", "batch_size", "doc", "id", "op", "prov", "time"];
    let keys = sorted_keys(fields);
    if keys != want && keys != with_prov {
        return Err(unreadable("a body has the fields of docs/ot.md, Messages"));
    }
    let get = |key: &str| member(fields, key);
    let name = |key: &str, kind: ErrorKind| match get(key) {
        Json::String(s) if valid_name(s) => Ok(s.clone()),
        Json::String(s) => Err(error(kind, format!("{key} `{}` is not [a-z0-9_-]{{1,64}}", clip(s)))),
        _ => Err(error(kind, format!("{key} is not a string"))),
    };
    let author = name("author", ErrorKind::BadAuthor)?;
    let doc = name("doc", ErrorKind::BadDoc)?;
    let id = name("id", ErrorKind::BadId)?;
    let int = |key: &str| {
        integer(get(key)).ok_or_else(|| error(ErrorKind::BadComponent, format!("{key} is not 0 to 2^53 - 1")))
    };
    let base = int("base")?;
    let base_head = match get("base_head") {
        Json::String(h) if valid_hex(h) => h.clone(),
        _ => return Err(unreadable("base_head is 64 lowercase hex digits")),
    };
    let after = match get("after") {
        Json::Null => None,
        Json::String(h) if valid_hex(h) => Some(h.clone()),
        _ => return Err(unreadable("after is null or 64 lowercase hex digits")),
    };
    let batch_size = int("batch_size")?;
    if !(1..=MAX_BATCH_OPS as u64).contains(&batch_size) {
        return Err(error(ErrorKind::BadComponent, "batch_size is 1 to 1024"));
    }
    let time = int("time")?;
    let op = parse_op(get("op"))?;
    let prov = match fields.iter().find(|(key, _)| key == "prov") {
        Some((_, prov)) => {
            check_prov(prov)?;
            Some(prov.clone())
        }
        None => None,
    };
    Ok(Body { after, author, base, base_head, batch_size, doc, id, op, prov, time })
}

// Server keys (docs/ot.md, "Server keys").

/// One key of a note's server-key record: it covers revisions from
/// `from_revision` up to the next key's `from_revision` - 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRange {
    pub key: String,
    pub from_revision: u64,
}

/// The key whose range holds `revision`.
pub fn covering_key(record: &[KeyRange], revision: u64) -> Option<&KeyRange> {
    record.iter().rev().find(|k| k.from_revision <= revision)
}

/// A server statement of the head of one revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadStatement {
    pub doc: String,
    pub revision: u64,
    pub head: String,
    pub server_key: String,
    pub sig_valid: bool,
}

/// The signed value of a head: `{"doc", "head", "revision", "server_key"}`.
pub fn head_json(doc: &str, revision: u64, head: &str, server_key: &str) -> Json {
    object(vec![
        ("doc", string(doc)),
        ("head", string(head)),
        ("revision", number(revision)),
        ("server_key", string(server_key)),
    ])
}

/// A rotation: the outgoing key names the next key and the first revision
/// it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rotation {
    pub doc: String,
    pub revision: u64,
    pub new_key: String,
    pub server_key: String,
    pub sig_valid: bool,
}

pub fn rotation_json(r: &Rotation) -> Json {
    object(vec![("doc", string(&r.doc)), ("new_key", string(&r.new_key)), ("revision", number(r.revision))])
}

fn all_forgotten(record: &[KeyRange], forgotten: &BTreeSet<String>) -> bool {
    record.iter().all(|k| forgotten.contains(&k.key))
}

/// A head statement verifies only for the verifier's own note, and only
/// under the live key whose range holds its revision. The note is the
/// verifier's input: the statement's `doc` stands for the note it was signed
/// for, which in real bytes is what the signature covers.
pub fn verify_head(
    note: &str,
    record: &[KeyRange],
    forgotten: &BTreeSet<String>,
    s: &HeadStatement,
) -> Result<(), ErrorKind> {
    if s.doc != note {
        return Err(ErrorKind::WrongDocument);
    }
    if all_forgotten(record, forgotten) {
        return Err(ErrorKind::UnknownServer);
    }
    match covering_key(record, s.revision) {
        Some(k) if k.key == s.server_key && !forgotten.contains(&k.key) => {}
        _ => return Err(ErrorKind::WrongServerKey),
    }
    if !s.sig_valid {
        return Err(ErrorKind::BadSignature);
    }
    Ok(())
}

/// A rotation verifies when the current key signs it, it moves the range
/// forward, it binds a key the record does not hold, and it starts above
/// `signed_up_to`, the highest revision for which the verifier holds a
/// signed head: a rotation may never reach back over a signed head.
pub fn verify_rotation(
    note: &str,
    record: &[KeyRange],
    forgotten: &BTreeSet<String>,
    signed_up_to: u64,
    r: &Rotation,
) -> Result<(), ErrorKind> {
    if r.doc != note {
        return Err(ErrorKind::WrongDocument);
    }
    if all_forgotten(record, forgotten) {
        return Err(ErrorKind::UnknownServer);
    }
    let current = record.last().unwrap();
    if r.server_key != current.key
        || forgotten.contains(&current.key)
        || r.revision <= current.from_revision
        || record.iter().any(|k| k.key == r.new_key)
    {
        return Err(ErrorKind::WrongServerKey);
    }
    if r.revision <= signed_up_to {
        return Err(ErrorKind::RetroactiveRotation);
    }
    if !r.sig_valid {
        return Err(ErrorKind::BadSignature);
    }
    Ok(())
}

/// A kept `ServerForkProof`: the two heads, and the key record and forgotten
/// keys that held when it was found. It is checked against those, never
/// against a later record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerForkProof {
    pub a: HeadStatement,
    pub b: HeadStatement,
    pub record: Vec<KeyRange>,
    pub forgotten: BTreeSet<String>,
}

pub fn verify_fork_proof(note: &str, proof: &ServerForkProof) -> bool {
    is_server_fork(note, &proof.record, &proof.forgotten, &proof.a, &proof.b)
}

/// Two statements are a `ServerForkProof` when both verify, for the
/// verifier's note, under the key for their revision and they name one
/// revision with different heads.
pub fn is_server_fork(
    note: &str,
    record: &[KeyRange],
    forgotten: &BTreeSet<String>,
    a: &HeadStatement,
    b: &HeadStatement,
) -> bool {
    a.revision == b.revision
        && a.head != b.head
        && verify_head(note, record, forgotten, a).is_ok()
        && verify_head(note, record, forgotten, b).is_ok()
}

/// Whether a rotation is one that key `K`, a server key of the note, could
/// really have signed: it is for the verifier's note; `K` is in the record
/// and not forgotten; it moves forward from `K`'s own `from_revision`; it
/// binds a key other than `K`; and its signature verifies. It need not be
/// the rotation the verifier applied, and the retroactive rule does not
/// apply: a proof is about what `K` signed, not about what to accept.
pub fn rotation_by_record_key(
    note: &str,
    record: &[KeyRange],
    forgotten: &BTreeSet<String>,
    r: &Rotation,
) -> bool {
    r.doc == note
        && r.sig_valid
        && !forgotten.contains(&r.server_key)
        && r.new_key != r.server_key
        && record.iter().any(|k| k.key == r.server_key && r.revision > k.from_revision)
}

/// A `RotationForkProof`, with the key record and forgotten keys it is
/// checked against (the verifier's own, or those stored with a kept proof).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RotationForkProof {
    /// A rotation signed by `K` at revision `R`, and a head signed by `K`
    /// for a revision at or above `R`: `K` signed past its own retirement.
    RotationThenHead { rotation: Rotation, head: HeadStatement },
    /// Two different rotations signed by one key `K` for one note: the
    /// server showed different successors, or switch revisions, to
    /// different clients.
    TwoRotations { a: Rotation, b: Rotation },
}

/// Whether a `RotationForkProof` holds for the verifier's note under a key
/// record and forgotten keys. The key must be one of the note's server keys
/// and not forgotten, so no member can forge a proof with a key of its own.
pub fn is_rotation_fork(
    note: &str,
    record: &[KeyRange],
    forgotten: &BTreeSet<String>,
    proof: &RotationForkProof,
) -> bool {
    match proof {
        RotationForkProof::RotationThenHead { rotation, head } => {
            rotation_by_record_key(note, record, forgotten, rotation)
                && head.doc == note
                && head.sig_valid
                && head.server_key == rotation.server_key
                && head.revision >= rotation.revision
        }
        RotationForkProof::TwoRotations { a, b } => {
            rotation_by_record_key(note, record, forgotten, a)
                && rotation_by_record_key(note, record, forgotten, b)
                && a.server_key == b.server_key
                && (a.new_key != b.new_key || a.revision != b.revision)
        }
    }
}

/// Builds a key record from the receiver's own genesis key and a chain of
/// signed rotations, by the rotation rules of docs/ot.md, Server keys, item
/// 2.3: each is for the note, signed by the current key of the record so far
/// (not forgotten by the receiver), moves forward, and binds a new key. A
/// rotation at revision 0 is refused (Signed heads, item 8.1) by
/// `verify_rotation` itself: the genesis key's `from_revision` is 0, so no
/// rotation at 0 moves forward. The retroactive rule is the receiver's own
/// acceptance rule, not part of building a proof's record.
pub fn record_from_chain(
    note: &str,
    genesis_key: &str,
    chain: &[Rotation],
    forgotten: &BTreeSet<String>,
) -> Result<Vec<KeyRange>, ErrorKind> {
    let mut record = vec![KeyRange { key: genesis_key.to_string(), from_revision: 0 }];
    for rotation in chain {
        verify_rotation(note, &record, forgotten, 0, rotation)?;
        record.push(KeyRange { key: rotation.new_key.clone(), from_revision: rotation.revision });
    }
    Ok(record)
}

/// A proof as one member sends it to another. It carries the signed
/// rotations from the genesis key, never a bare record: the receiver builds
/// the record itself from its own genesis key and applies its own forgotten
/// keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SharedProof {
    ServerFork { a: HeadStatement, b: HeadStatement, chain: Vec<Rotation> },
    Rotation { proof: RotationForkProof, chain: Vec<Rotation> },
}

/// Whether a shared proof holds for a receiver with its own note, genesis
/// key and forgotten keys.
pub fn verify_shared_proof(
    note: &str,
    genesis_key: &str,
    forgotten: &BTreeSet<String>,
    shared: &SharedProof,
) -> bool {
    let chain = match shared {
        SharedProof::ServerFork { chain, .. } | SharedProof::Rotation { chain, .. } => chain,
    };
    let Ok(record) = record_from_chain(note, genesis_key, chain, forgotten) else {
        return false;
    };
    match shared {
        SharedProof::ServerFork { a, b, .. } => is_server_fork(note, &record, forgotten, a, b),
        SharedProof::Rotation { proof, .. } => is_rotation_fork(note, &record, forgotten, proof),
    }
}

/// The cap on a shared `ServerForkProof` or `RotationForkProof`'s text,
/// counted before it is parsed: 1 MiB (docs/ot.md, Signed heads, item 9.5).
pub const MAX_SHARED_PROOF_BYTES: usize = 1_048_576;

/// A shared proof's wire form: `{"a", "b", "chain", "kind"}` (docs/ot.md,
/// Signed heads, item 8.4).
pub fn shared_proof_json(shared: &SharedProof) -> Json {
    let (a, b, chain, kind) = match shared {
        SharedProof::ServerFork { a, b, chain } => {
            (head_statement_json(a), head_statement_json(b), chain, "server-fork")
        }
        SharedProof::Rotation { proof: RotationForkProof::RotationThenHead { rotation, head }, chain } => {
            (signed_rotation_json(rotation), head_statement_json(head), chain, "rotation-then-head")
        }
        SharedProof::Rotation { proof: RotationForkProof::TwoRotations { a, b }, chain } => {
            (signed_rotation_json(a), signed_rotation_json(b), chain, "two-rotations")
        }
    };
    object(vec![
        ("a", a),
        ("b", b),
        ("chain", Json::List(chain.iter().map(signed_rotation_json).collect())),
        ("kind", string(kind)),
    ])
}

/// Reads a shared `ServerForkProof` or `RotationForkProof` (docs/ot.md,
/// Signed heads, item 8.4): the bytes are capped before they are parsed,
/// then the JSON profile and the shape are checked. It checks nothing about
/// acceptance: not even that `doc` is the receiver's own note id.
pub fn read_shared_proof(text: &str) -> Result<SharedProof, OtError> {
    if text.len() > MAX_SHARED_PROOF_BYTES {
        return Err(error(ErrorKind::Unreadable, "the proof is over 1 MiB"));
    }
    let json = super::json::parse(text).map_err(|_| error(ErrorKind::Unreadable, "the proof is not JSON"))?;
    let m = shaped(&json, &["a", "b", "chain", "kind"], ErrorKind::Unreadable, "a shared proof")?;
    let Json::List(chain_list) = member(m, "chain") else {
        return Err(error(ErrorKind::Unreadable, "chain is a list"));
    };
    let chain: Vec<Rotation> = chain_list.iter().map(read_rotation).collect::<Result<_, _>>()?;
    match member(m, "kind") {
        Json::String(k) if k == "server-fork" => Ok(SharedProof::ServerFork {
            a: read_head_statement(member(m, "a"))?,
            b: read_head_statement(member(m, "b"))?,
            chain,
        }),
        Json::String(k) if k == "rotation-then-head" => Ok(SharedProof::Rotation {
            proof: RotationForkProof::RotationThenHead {
                rotation: read_rotation(member(m, "a"))?,
                head: read_head_statement(member(m, "b"))?,
            },
            chain,
        }),
        Json::String(k) if k == "two-rotations" => Ok(SharedProof::Rotation {
            proof: RotationForkProof::TwoRotations {
                a: read_rotation(member(m, "a"))?,
                b: read_rotation(member(m, "b"))?,
            },
            chain,
        }),
        _ => Err(error(ErrorKind::Unreadable, "kind is server-fork, rotation-then-head or two-rotations")),
    }
}

// Author fork proofs (docs/ot.md, Signing, items 5 and 6).

/// The cap on a shared author `ForkProof`'s text, counted before it is
/// parsed: 4 MiB, which holds two sides of one entry each, however large
/// (docs/ot.md, Signing, item 6.8).
pub const MAX_PROOF_BYTES: usize = 4_194_304;

/// The deepest a value may sit in a shared author `ForkProof` (docs/ot.md,
/// Signing, item 6.7.3): 65, one level past `MAX_DEPTH`, since an entry's
/// body sits one level deeper in a proof than a body sits in a message. The
/// root is at 0 in both:
/// 1. a message: `ops` 1, the signed op 2, its body 3, the body's `prov` 4;
/// 2. a proof: a side 1, `entries` 2, the entry 3, its body 4, `prov` 5.
///
/// So a `prov` `MAX_PROV_DEPTH` deep, which a message carries at
/// 4 + 60 = 64, sits at 5 + 60 = 65 in a proof's entry, as does a value of
/// the body's `op` at 64 of its message. A side's `signed` body sits at 3,
/// as in a message, and `check_prov` holds each `prov` to `MAX_PROV_DEPTH`.
pub const MAX_PROOF_DEPTH: usize = 5 + MAX_PROV_DEPTH;

/// The cap on a side's `chain`, as compact JCS text: 1 MiB, the cap of a
/// shared proof (docs/ot.md, Signing, item 6.7.5; Signed heads, item 9.5).
pub const MAX_CHAIN_BYTES: usize = 1_048_576;

/// A log entry as evidence carries it: `{"body", "hash", "op", "prev",
/// "revision"}` (The server, item 2).
#[derive(Clone, Debug, PartialEq)]
pub struct LoggedEntry {
    pub body: Body,
    pub hash: String,
    pub op: Op,
    pub prev: String,
    pub revision: u64,
}

pub fn logged_entry_json(e: &LoggedEntry) -> Json {
    object(vec![
        ("body", body_json(&e.body)),
        ("hash", string(&e.hash)),
        ("op", op_json(&e.op)),
        ("prev", string(&e.prev)),
        ("revision", number(e.revision)),
    ])
}

/// One side of an author `ForkProof`: a signed body, and the evidence that a
/// server logged it. `entries[0]` holds the body; the entries run, inside
/// the body's batch, to the revision `statement` signs a head for.
#[derive(Clone, Debug, PartialEq)]
pub struct Accepted {
    pub signed: SignedOp,
    pub entries: Vec<LoggedEntry>,
    pub statement: HeadStatement,
}

/// A side as one member sends it to another: with the signed rotations from
/// the genesis key that bind the key of its statement.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedSide {
    pub chain: Vec<Rotation>,
    pub side: Accepted,
}

/// A shared author `ForkProof`: `{"a", "b", "kind"}`, with `kind`
/// `author-fork`, and each side `{"chain", "entries", "signed",
/// "statement"}`.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthorForkProof {
    pub a: SharedSide,
    pub b: SharedSide,
}

pub fn head_statement_json(s: &HeadStatement) -> Json {
    object(vec![
        ("doc", string(&s.doc)),
        ("head", string(&s.head)),
        ("revision", number(s.revision)),
        ("server_key", string(&s.server_key)),
        ("sig", string(if s.sig_valid { "valid" } else { "invalid" })),
    ])
}

pub fn signed_rotation_json(r: &Rotation) -> Json {
    object(vec![
        ("doc", string(&r.doc)),
        ("new_key", string(&r.new_key)),
        ("revision", number(r.revision)),
        ("server_key", string(&r.server_key)),
        ("sig", string(if r.sig_valid { "valid" } else { "invalid" })),
    ])
}

pub fn shared_side_json(shared: &SharedSide) -> Json {
    object(vec![
        ("chain", Json::List(shared.chain.iter().map(signed_rotation_json).collect())),
        ("entries", Json::List(shared.side.entries.iter().map(logged_entry_json).collect())),
        ("signed", signed_op_json(&shared.side.signed)),
        ("statement", head_statement_json(&shared.side.statement)),
    ])
}

pub fn author_fork_json(proof: &AuthorForkProof) -> Json {
    object(vec![
        ("a", shared_side_json(&proof.a)),
        ("b", shared_side_json(&proof.b)),
        ("kind", string("author-fork")),
    ])
}

fn hex_member(members: &[(String, Json)], key: &str) -> Result<String, OtError> {
    match member(members, key) {
        Json::String(h) if valid_hex(h) => Ok(h.clone()),
        _ => Err(error(ErrorKind::Unreadable, format!("{key} is 64 lowercase hex digits"))),
    }
}

fn name_member(members: &[(String, Json)], key: &str) -> Result<String, OtError> {
    match member(members, key) {
        Json::String(s) if valid_name(s) => Ok(s.clone()),
        _ => Err(error(ErrorKind::Unreadable, format!("{key} is [a-z0-9_-]{{1,64}}"))),
    }
}

fn uint_member(members: &[(String, Json)], key: &str) -> Result<u64, OtError> {
    integer(member(members, key))
        .ok_or_else(|| error(ErrorKind::BadComponent, format!("{key} is not 0 to 2^53 - 1")))
}

fn sig_member(members: &[(String, Json)]) -> Result<bool, OtError> {
    match member(members, "sig") {
        Json::String(s) if s == "valid" => Ok(true),
        Json::String(s) if s == "invalid" => Ok(false),
        _ => Err(error(ErrorKind::Unreadable, "sig is valid or invalid")),
    }
}

fn read_head_statement(json: &Json) -> Result<HeadStatement, OtError> {
    let m = shaped(
        json,
        &["doc", "head", "revision", "server_key", "sig"],
        ErrorKind::Unreadable,
        "a head in a proof",
    )?;
    Ok(HeadStatement {
        doc: name_member(m, "doc")?,
        revision: uint_member(m, "revision")?,
        head: hex_member(m, "head")?,
        server_key: hex_member(m, "server_key")?,
        sig_valid: sig_member(m)?,
    })
}

fn read_rotation(json: &Json) -> Result<Rotation, OtError> {
    let m = shaped(
        json,
        &["doc", "new_key", "revision", "server_key", "sig"],
        ErrorKind::Unreadable,
        "a rotation",
    )?;
    Ok(Rotation {
        doc: name_member(m, "doc")?,
        revision: uint_member(m, "revision")?,
        new_key: hex_member(m, "new_key")?,
        server_key: hex_member(m, "server_key")?,
        sig_valid: sig_member(m)?,
    })
}

fn read_logged_entry(json: &Json) -> Result<LoggedEntry, OtError> {
    let m = shaped(json, &["body", "hash", "op", "prev", "revision"], ErrorKind::Unreadable, "a log entry")?;
    Ok(LoggedEntry {
        body: read_body(member(m, "body"))?,
        hash: hex_member(m, "hash")?,
        op: parse_logged_op(member(m, "op"))?,
        prev: hex_member(m, "prev")?,
        revision: uint_member(m, "revision")?,
    })
}

fn read_shared_side(json: &Json) -> Result<SharedSide, OtError> {
    let m = shaped(
        json,
        &["chain", "entries", "signed", "statement"],
        ErrorKind::Unreadable,
        "a side of an author proof",
    )?;
    let (Json::List(chain), Json::List(entries)) = (member(m, "chain"), member(m, "entries")) else {
        return Err(error(ErrorKind::Unreadable, "chain and entries are lists"));
    };
    if canonical_bytes("", member(m, "chain")).len() > MAX_CHAIN_BYTES {
        return Err(error(ErrorKind::Unreadable, "the chain is over 1 MiB"));
    }
    Ok(SharedSide {
        chain: chain.iter().map(read_rotation).collect::<Result<_, _>>()?,
        side: Accepted {
            signed: read_signed_op(member(m, "signed"))?,
            entries: entries.iter().map(read_logged_entry).collect::<Result<_, _>>()?,
            statement: read_head_statement(member(m, "statement"))?,
        },
    })
}

/// Reads a shared author `ForkProof` (docs/ot.md, Signing, item 6.7): the
/// bytes are capped before they are parsed, then the JSON profile, with
/// values nested at most `MAX_PROOF_DEPTH` deep, and the shape are checked.
/// It checks nothing about acceptance.
pub fn read_author_fork(text: &str) -> Result<AuthorForkProof, OtError> {
    if text.len() > MAX_PROOF_BYTES {
        return Err(error(ErrorKind::Unreadable, "the proof is over 4 MiB"));
    }
    let json = super::json::parse_within(text, MAX_PROOF_DEPTH)
        .map_err(|_| error(ErrorKind::Unreadable, "the proof is not JSON"))?;
    let m = shaped(&json, &["a", "b", "kind"], ErrorKind::Unreadable, "an author proof")?;
    if !matches!(member(m, "kind"), Json::String(k) if k == "author-fork") {
        return Err(error(ErrorKind::Unreadable, "kind is author-fork"));
    }
    Ok(AuthorForkProof { a: read_shared_side(member(m, "a"))?, b: read_shared_side(member(m, "b"))? })
}

/// Two bodies of one batch, in order: the second's `after` is the digest of
/// the first, and they share what a batch shares (Messages, item 3).
fn next_in_batch(first: &Body, next: &Body) -> bool {
    next.after.as_deref() == Some(body_digest(first).as_str())
        && next.author == first.author
        && next.doc == first.doc
        && next.base == first.base
        && next.base_head == first.base_head
        && next.batch_size == first.batch_size
}

/// Whether one side's evidence shows that a server key of the verifier's
/// note logged its body (docs/ot.md, Signing, item 6.2). The author's
/// signature is the caller's check.
pub fn check_accepted(
    note: &str,
    record: &[KeyRange],
    forgotten: &BTreeSet<String>,
    side: &Accepted,
) -> Result<(), &'static str> {
    let (Some(first), Some(last)) = (side.entries.first(), side.entries.last()) else {
        return Err("not-accepted");
    };
    if side.entries.len() as u64 > first.body.batch_size {
        return Err("not-accepted");
    }
    if side.entries.iter().any(|e| e.hash != entry_hash(&e.body, &e.op, &e.prev, e.revision)) {
        return Err("entry-hash");
    }
    if first.body != side.signed.body {
        return Err("not-accepted");
    }
    if side.entries.windows(2).any(|w| w[1].prev != w[0].hash || w[1].revision != w[0].revision + 1) {
        return Err("not-accepted");
    }
    if side.entries.windows(2).any(|w| !next_in_batch(&w[0].body, &w[1].body)) {
        return Err("not-accepted");
    }
    if side.statement.doc != note {
        return Err("not-accepted");
    }
    verify_head(note, record, forgotten, &side.statement).map_err(ErrorKind::as_str)?;
    if side.statement.revision != last.revision || side.statement.head != last.hash {
        return Err("not-accepted");
    }
    Ok(())
}

/// Whether two sides are an author `ForkProof` for the verifier's note, each
/// checked under its own key record (docs/ot.md, Signing, item 6.5). The
/// error is the first check that fails, in the order of item 6.5.
pub fn check_author_fork(
    note: &str,
    (record_a, record_b): (&[KeyRange], &[KeyRange]),
    forgotten: &BTreeSet<String>,
    a: &Accepted,
    b: &Accepted,
) -> Result<(), &'static str> {
    check_pair(note, &a.signed, &b.signed)?;
    check_accepted(note, record_a, forgotten, a)?;
    check_accepted(note, record_b, forgotten, b)
}

/// The checks on the two signed bodies, before any evidence (docs/ot.md,
/// Signing, item 6.5, items 1 to 7).
fn check_pair(note: &str, x: &SignedOp, y: &SignedOp) -> Result<(), &'static str> {
    if x.body.doc != y.body.doc {
        return Err("different-document");
    }
    if x.body.doc != note {
        return Err("wrong-document");
    }
    if x.body.author != y.body.author {
        return Err("different-author");
    }
    if x.body.id != y.body.id {
        return Err("different-id");
    }
    if x.replica_key != y.replica_key {
        return Err("different-key");
    }
    if !x.sig_valid || !y.sig_valid {
        return Err("bad-signature");
    }
    if body_json(&x.body) == body_json(&y.body) {
        return Err("same-bytes");
    }
    Ok(())
}

/// The record a shared side is checked under: from the receiver's genesis
/// key and the side's own chain, with the receiver's forgotten keys.
fn side_record(
    note: &str,
    genesis_key: &str,
    forgotten: &BTreeSet<String>,
    shared: &SharedSide,
) -> Result<Vec<KeyRange>, &'static str> {
    record_from_chain(note, genesis_key, &shared.chain, forgotten).map_err(ErrorKind::as_str)
}

/// Whether a shared author `ForkProof` holds for a receiver with its own
/// note, genesis key and forgotten keys: each side's record is built from
/// its own chain and the receiver's genesis key (Signed heads, item 8), then
/// each side is checked under its record.
pub fn verify_author_fork(
    note: &str,
    genesis_key: &str,
    forgotten: &BTreeSet<String>,
    proof: &AuthorForkProof,
) -> Result<(), &'static str> {
    // The pair checks come first, then each side: its chain, then its
    // evidence.
    check_pair(note, &proof.a.side.signed, &proof.b.side.signed)?;
    for shared in [&proof.a, &proof.b] {
        let record = side_record(note, genesis_key, forgotten, shared)?;
        check_accepted(note, &record, forgotten, &shared.side)?;
    }
    Ok(())
}

/// A head as a statement carries it: the head and the key that signed it.
/// The wire form adds the signature: `{"head", "server_key", "sig"}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerHead {
    pub head: String,
    pub server_key: String,
}

/// One entry of the server log: the signed body as the author sent it, the
/// op as transformed and applied, the hash chain, and the server key that
/// signed the entry's head.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub body: Body,
    pub op: Op,
    pub prev: String,
    pub revision: u64,
    pub hash: String,
    pub server_key: String,
}

/// A reply names the batch by its ids, and names a revision with its signed
/// head: for an ack or a duplicate, the batch's last op; for
/// `head-mismatch`, the message's base; for any other error, the server's
/// head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ack { ids: Vec<String>, revision: u64, at: ServerHead },
    Duplicate { ids: Vec<String>, revision: u64, at: ServerHead },
    Error { ids: Vec<String>, kind: ErrorKind, revision: u64, at: ServerHead },
}

impl Reply {
    fn parts(&self) -> (&[String], u64, &ServerHead) {
        match self {
            Reply::Ack { ids, revision, at }
            | Reply::Duplicate { ids, revision, at }
            | Reply::Error { ids, revision, at, .. } => (ids, *revision, at),
        }
    }
}

pub fn signed_head_json(at: &ServerHead) -> Json {
    object(vec![("head", string(&at.head)), ("server_key", string(&at.server_key)), ("sig", string("valid"))])
}

pub fn reply_json(doc: &str, reply: &Reply) -> Json {
    let (ids, revision, at) = reply.parts();
    let ids = Json::List(ids.iter().map(|id| string(id)).collect());
    let mut members = vec![("doc", string(doc)), ("head", signed_head_json(at)), ("ids", ids)];
    match reply {
        Reply::Ack { .. } => members.push(("kind", string("ack"))),
        Reply::Duplicate { .. } => members.push(("kind", string("duplicate"))),
        Reply::Error { kind, .. } => {
            members.push(("error", string(kind.as_str())));
            members.push(("kind", string("error")));
        }
    }
    members.push(("revision", number(revision)));
    object(members)
}

pub struct Server {
    pub doc: String,
    /// The tree at each revision, from 0.
    pub states: Vec<Tree>,
    /// The head at each revision, from 0, and the key that signed it.
    pub heads: Vec<String>,
    pub head_keys: Vec<String>,
    pub log: Vec<Entry>,
    /// The oldest base the server accepts.
    pub floor: u64,
    /// The note's server-key record, and the rotations that built it.
    pub keys: Vec<KeyRange>,
    pub rotations: Vec<Rotation>,
    /// For each accepted (author, id): the digest of the message that
    /// carried it, and the revision of that message's last op.
    accepted: HashMap<(String, String), (String, u64)>,
    /// For each refused (author, id): the digest of the message that
    /// carried it.
    refused_ids: HashMap<(String, String), String>,
    /// For each refused message, by digest: the reply it got.
    refused: HashMap<String, Reply>,
    pub tp1_checks: usize,
    /// Whether the server checks TP1 at every transform; the oracle does,
    /// the largest limit builds do not.
    pub check_tp1: bool,
    /// Every block id the tree has ever held, from the genesis on: a new
    /// block never takes one (docs/ot.md, The server, item 3.12).
    pub block_ids: HashSet<String>,
    /// The transform budget for one message, in component pairs; `None`
    /// for a replay, which applies no floor and no budget.
    pub budget: Option<u64>,
    /// The apply budget for one message (`APPLY_BUDGET`); `None` for a
    /// replay.
    pub apply_budget: Option<u64>,
    /// For a capped replay only: one charge carried from message to
    /// message, so that its budget bounds the whole replay, not one message
    /// (`verify_log_capped`). `None` everywhere else.
    pub replay_charge: Option<Charge>,
    /// For a capped replay only: the transform charge, the products of op
    /// weights that its steps cost, carried from message to message under
    /// one cap, as `replay_charge` is. `None` everywhere else.
    pub replay_transform: Option<Charge>,
    /// For a capped replay only: the trees it keeps. `states` then holds
    /// the head's tree alone, and an empty tree at every other revision.
    /// `None` everywhere else: `states` holds every tree.
    pub kept: Option<Kept>,
    /// The host's rule, as a vector's `{"receive", "rule"}` step sets it
    /// for one message: the kind it answers for every op (docs/ot.md, The
    /// server, item 8). `None` admits every op, as a replay does.
    pub rule: Option<String>,
}

/// The trees a capped replay keeps (`verify_log_capped`): the head's, in
/// `states`, and each tree that a batch not yet replayed names as its
/// `base`, as its canonical text, so that a kept tree holds its canonical
/// bytes and no more. A tree is freed after its last use.
#[derive(Clone, Debug, Default)]
pub struct Kept {
    /// For each revision that a batch not yet replayed names as its base:
    /// how many such batches.
    pub uses: BTreeMap<u64, u64>,
    /// The canonical text of each kept tree but the head's, by revision.
    pub texts: BTreeMap<u64, String>,
    /// The head tree's canonical bytes.
    pub head_bytes: u64,
    /// The canonical bytes kept now (every text, and the head's tree), the
    /// most kept at once so far, and the most that may be.
    pub held: u64,
    pub peak: u64,
    pub max_held: u64,
}

impl Kept {
    /// Counts `bytes` more kept, and gives whether the total passes its cap.
    fn hold(&mut self, bytes: u64) -> bool {
        self.held = self.held.saturating_add(bytes);
        self.peak = self.peak.max(self.held);
        self.held > self.max_held
    }

    /// The canonical bytes of the tree at `revision`, if the replay keeps it.
    pub fn bytes_at(&self, revision: u64, head: u64) -> Option<u64> {
        if revision == head {
            Some(self.head_bytes)
        } else {
            self.texts.get(&revision).map(|t| t.len() as u64)
        }
    }
}

/// Reads a tree from the canonical text that `tree_json` gave it, with no
/// cap checked, since a logged op may pass a cap that a client's op may not:
/// a tree that a capped replay kept.
fn read_kept_tree(text: &str) -> Result<Tree, String> {
    let json = super::json::parse(text)?;
    let m = shaped(&json, &["body", "meta"], ErrorKind::BadComponent, "a tree").map_err(|e| e.to_string())?;
    let meta = read_props(member(m, "meta"), "meta", false).map_err(|e| e.to_string())?;
    let Json::List(body) = member(m, "body") else {
        return Err("a kept tree's body is a list".to_string());
    };
    let body =
        body.iter().map(|j| read_block(j, false)).collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    Ok(Tree { meta, body })
}

impl Server {
    pub fn new(doc: &str, server_key: &str, initial: Tree) -> Result<Server, OtError> {
        check_tree(&initial)?;
        let head = genesis_head(doc, server_key, &initial);
        Ok(Server {
            doc: doc.to_string(),
            block_ids: block_ids(&initial.body).into_iter().collect(),
            budget: Some(TRANSFORM_BUDGET),
            apply_budget: Some(APPLY_BUDGET),
            states: vec![initial],
            heads: vec![head],
            head_keys: vec![server_key.to_string()],
            log: Vec::new(),
            floor: 0,
            keys: vec![KeyRange { key: server_key.to_string(), from_revision: 0 }],
            rotations: Vec::new(),
            accepted: HashMap::new(),
            refused_ids: HashMap::new(),
            refused: HashMap::new(),
            tp1_checks: 0,
            check_tp1: true,
            replay_charge: None,
            replay_transform: None,
            kept: None,
            rule: None,
        })
    }

    pub fn head(&self) -> u64 {
        self.log.len() as u64
    }

    pub fn tree(&self) -> &Tree {
        self.states.last().unwrap()
    }

    fn head_hash(&self) -> String {
        self.heads.last().unwrap().clone()
    }

    /// The signed head of a revision, as it was signed when it was made.
    fn signed(&self, revision: u64) -> ServerHead {
        ServerHead {
            head: self.heads[revision as usize].clone(),
            server_key: self.head_keys[revision as usize].clone(),
        }
    }

    fn current_key(&self) -> String {
        self.keys.last().unwrap().key.clone()
    }

    /// Rotates to `new_key`, which covers the next revision on. The outgoing
    /// key signs the rotation.
    pub fn rotate(&mut self, new_key: &str) -> Result<Rotation, String> {
        let rotation = Rotation {
            doc: self.doc.clone(),
            revision: self.head() + 1,
            new_key: new_key.to_string(),
            server_key: self.current_key(),
            sig_valid: true,
        };
        verify_rotation(&self.doc, &self.keys, &BTreeSet::new(), self.head(), &rotation)
            .map_err(|kind| format!("rotation to {new_key}: {}", kind.as_str()))?;
        self.keys.push(KeyRange { key: new_key.to_string(), from_revision: rotation.revision });
        self.rotations.push(rotation.clone());
        Ok(rotation)
    }

    /// The evidence that this server logged the body of revision `from`: the
    /// entries from `from` to `to`, and the signed head of `to`
    /// (docs/ot.md, Signing, item 6.1). The body is signed under
    /// `replica_key`.
    pub fn evidence(&self, from: u64, to: u64, replica_key: &str) -> Accepted {
        let entries: Vec<LoggedEntry> = self.log[from as usize - 1..to as usize]
            .iter()
            .map(|e| LoggedEntry {
                body: e.body.clone(),
                hash: e.hash.clone(),
                op: e.op.clone(),
                prev: e.prev.clone(),
                revision: e.revision,
            })
            .collect();
        let at = self.signed(to);
        Accepted {
            signed: SignedOp {
                body: entries[0].body.clone(),
                replica_key: replica_key.to_string(),
                sig_valid: true,
            },
            entries,
            statement: HeadStatement {
                doc: self.doc.clone(),
                revision: to,
                head: at.head,
                server_key: at.server_key,
                sig_valid: true,
            },
        }
    }

    fn known(&self, key: &(String, String)) -> bool {
        self.accepted.contains_key(key) || self.refused_ids.contains_key(key)
    }

    /// Refuses a message whose signatures verified, and uses up each of its
    /// (author, id) keys that is new. The server keeps the message's digest
    /// and reply, not the message.
    fn refuse(&mut self, message: &Message, kind: ErrorKind) -> Reply {
        let revision = if kind == ErrorKind::HeadMismatch { message.base } else { self.head() };
        let reply = Reply::Error { ids: message.ids(), kind, revision, at: self.signed(revision) };
        let digest = message.digest();
        for key in message.keys() {
            if !self.known(&key) {
                self.refused_ids.insert(key, digest.clone());
            }
        }
        self.refused.entry(digest).or_insert_with(|| reply.clone());
        reply
    }

    /// The server's side of the wire: read the message, then handle it. A
    /// message the reader refuses records nothing.
    pub fn receive_text(&mut self, text: &str) -> Result<Reply, String> {
        match read_message(text) {
            Ok(message) => self.receive(&message),
            Err(e) => {
                let revision = self.head();
                Ok(Reply::Error { ids: Vec::new(), kind: e.kind, revision, at: self.signed(revision) })
            }
        }
    }

    /// docs/ot.md, "The server". A batch is checked whole before any of it
    /// is logged, so it is logged all or not at all.
    pub fn receive(&mut self, message: &Message) -> Result<Reply, String> {
        // Each component applied, at the base and at the head, adds its
        // charge to the message's apply total (docs/ot.md, The server,
        // item 3.11.3). A capped replay carries one total across messages.
        let mut charge = self.replay_charge.unwrap_or(Charge { total: 0, budget: self.apply_budget });
        // The transform budget is one message's; a capped replay carries one
        // total across messages, as for the apply charge.
        let mut transform = self.replay_transform.unwrap_or(Charge { total: 0, budget: self.budget });
        let reply = self.receive_charged(message, &mut charge, &mut transform);
        if self.replay_charge.is_some() {
            self.replay_charge = Some(charge);
        }
        if self.replay_transform.is_some() {
            self.replay_transform = Some(transform);
        }
        reply
    }

    /// The tree at revision `start`, as a batch based there starts from. A
    /// capped replay reads a kept tree back from its text, and frees it
    /// after its last use.
    fn base_tree(&mut self, start: u64) -> Result<Tree, String> {
        let head = self.head();
        let Some(kept) = self.kept.as_mut() else {
            return Ok(self.states[start as usize].clone());
        };
        let last_use = match kept.uses.get_mut(&start) {
            Some(n) => {
                *n -= 1;
                *n == 0
            }
            None => return Err(format!("revision {start}'s tree is not kept")),
        };
        if last_use {
            kept.uses.remove(&start);
        }
        if start == head {
            return Ok(self.states[head as usize].clone());
        }
        let text = if last_use { kept.texts.remove(&start) } else { kept.texts.get(&start).cloned() };
        let Some(text) = text else {
            return Err(format!("revision {start}'s tree is not kept"));
        };
        if last_use {
            kept.held -= text.len() as u64;
        }
        read_kept_tree(&text)
    }

    fn receive_charged(
        &mut self,
        message: &Message,
        charge: &mut Charge,
        steps: &mut Charge,
    ) -> Result<Reply, String> {
        let ids = message.ids();
        let bare = |kind| Reply::Error {
            ids: ids.clone(),
            kind,
            revision: self.head(),
            at: self.signed(self.head()),
        };
        if ids.is_empty() {
            return Ok(bare(ErrorKind::EmptyBatch));
        }
        if ids.len() > MAX_BATCH_OPS {
            return Ok(bare(ErrorKind::BatchTooLarge));
        }
        // Nothing is recorded for a message until every op's signature
        // verifies under the key bound to its author.
        if message.ops.iter().any(|b| !b.sig_valid) {
            return Ok(bare(ErrorKind::BadSignature));
        }
        let keys = message.keys();
        if keys.iter().any(|key| self.known(key)) {
            let digest = message.digest();
            if let Some((first, revision)) = self.accepted.get(&keys[0])
                && *first == digest
            {
                let revision = *revision;
                return Ok(Reply::Duplicate { ids, revision, at: self.signed(revision) });
            }
            if self.refused_ids.get(&keys[0]) == Some(&digest) {
                return Ok(self.refused[&digest].clone());
            }
            return Ok(self.refuse(message, ErrorKind::OpIdReused));
        }
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Ok(self.refuse(message, ErrorKind::OpIdReused));
        }
        if message.doc != self.doc {
            return Ok(self.refuse(message, ErrorKind::WrongDocument));
        }
        if message.base > self.head() {
            return Ok(self.refuse(message, ErrorKind::UnknownRevision));
        }
        if message.base < self.floor {
            return Ok(self.refuse(message, ErrorKind::RevisionExpired));
        }
        let start = message.base as usize;
        if message.base_head != self.heads[start] {
            return Ok(self.refuse(message, ErrorKind::HeadMismatch));
        }
        let mut own = self.base_tree(message.base)?;
        for batch_op in &message.ops {
            match apply_charged(&own, &batch_op.op, charge) {
                Ok(next) => own = next,
                Err(e) => return Ok(self.refuse(message, e.kind)),
            }
        }
        // The ops logged since `base`, and the tree each one applies to.
        // Each batch op is transformed past all of them; they are then
        // transformed past it, for the next batch op. Nothing is logged
        // until every op of the batch has applied.
        let mut concurrent: Vec<Op> = self.log[start..].iter().map(|e| e.op.clone()).collect();
        let mut states: Vec<Tree> =
            if self.check_tp1 { self.states[start..start + concurrent.len()].to_vec() } else { Vec::new() };
        let mut head_tree = self.tree().clone();
        // Each op's tree, or `None` for one that a capped replay does not
        // keep; and the canonical text of each tree it keeps for a later base.
        let mut transformed: Vec<(Op, Option<Tree>)> = Vec::new();
        let mut texts: Vec<(u64, String)> = Vec::new();
        let mut new_head_bytes = 0u64;
        let mut checking = self.check_tp1;
        let mut new_ids: HashSet<String> = HashSet::new();
        for (j, batch_op) in message.ops.iter().enumerate() {
            let mut op = batch_op.op.clone();
            for k in 0..concurrent.len() {
                if checking {
                    check_tp1(&states[k], &concurrent[k], &op)?;
                    self.tp1_checks += 1;
                    match apply(&states[k], &op) {
                        Ok(state) => states[k] = state,
                        // The op no longer applies, as with a block id that
                        // a concurrent op took: it is refused at the head.
                        Err(_) => checking = false,
                    }
                }
                // The transform budget: what this message's steps have cost
                // so far, counted before each step. A step costs the
                // product of the two ops' weights, each against the other
                // and at least one.
                steps.total = steps.total.saturating_add(step_cost(&op, &concurrent[k]));
                if steps.budget.is_some_and(|budget| steps.total > budget) {
                    return Ok(self.refuse(message, ErrorKind::RevisionExpired));
                }
                let past = transform(&concurrent[k], &op, Side::Left);
                op = transform(&op, &concurrent[k], Side::Right);
                concurrent[k] = past;
                // The op cap holds at every step, so a transform stops early.
                if op_bytes(&op) > MAX_OP_BYTES {
                    return Ok(self.refuse(message, ErrorKind::OpTooLarge));
                }
            }
            // At the head, the id check of Apply counts every id the tree
            // ever held, so that an anchor to an id never points at other
            // content. It takes the place of the check for two live blocks
            // with one id, in the order of the caps: any such pair holds an
            // id this op inserts, which the tree held before or which the
            // message inserts twice.
            let next = match apply_unchecked_charged(&head_tree, &op, charge) {
                Ok(next) => next,
                Err(e) => return Ok(self.refuse(message, e.kind)),
            };
            if let Err(e) = check_counts(&next) {
                return Ok(self.refuse(message, e.kind));
            }
            for component in &op {
                if let Component::Insert { value: Value::Block(block), .. } = component {
                    for id in block_ids(std::slice::from_ref(block)) {
                        if self.block_ids.contains(&id) || !new_ids.insert(id) {
                            return Ok(self.refuse(message, ErrorKind::BlockIdReused));
                        }
                    }
                }
            }
            if let Err(e) = check_bytes(&next) {
                return Ok(self.refuse(message, e.kind));
            }
            // The host's rule, after the op applies at the head (docs/ot.md,
            // The server, item 8). A kind not of the form
            // `<namespace>:<rule>` goes out as `host-rule`.
            if let Some(rule) = self.rule.clone() {
                return Ok(self.refuse(message, ErrorKind::host(&rule).unwrap_or(ErrorKind::HostRule)));
            }
            head_tree = next;
            // A capped replay keeps the batch's last tree, the new head, and
            // each tree before it that a later batch names as its base, and
            // counts their canonical bytes before it logs any of them.
            let Some(kept) = self.kept.as_mut() else {
                transformed.push((op, Some(head_tree.clone())));
                continue;
            };
            let revision = self.log.len() as u64 + 1 + j as u64;
            let over = if j + 1 == message.ops.len() {
                new_head_bytes = tree_bytes(&head_tree) as u64;
                let over = kept.hold(new_head_bytes);
                kept.held -= new_head_bytes;
                over
            } else if kept.uses.contains_key(&revision) {
                let text = jcs(&tree_json(&head_tree));
                let over = kept.hold(text.len() as u64);
                texts.push((revision, text));
                over
            } else {
                false
            };
            if over {
                return Ok(self.refuse(message, ErrorKind::RevisionExpired));
            }
            transformed.push((op, None));
        }
        self.block_ids.extend(new_ids);
        if let Some(kept) = self.kept.as_mut() {
            // The old head's tree stays as text if a later batch names it,
            // and is freed if none does; the new head takes its place.
            let old = self.log.len() as u64;
            let old_tree = std::mem::take(&mut self.states[old as usize]);
            if kept.uses.contains_key(&old) {
                kept.texts.insert(old, jcs(&tree_json(&old_tree)));
            } else {
                kept.held -= kept.head_bytes;
            }
            kept.texts.extend(texts);
            kept.head_bytes = new_head_bytes;
            kept.hold(new_head_bytes);
            if let Some(last) = transformed.last_mut() {
                last.1 = Some(head_tree);
            }
        }
        let server_key = self.current_key();
        for ((op, tree), body) in transformed.into_iter().zip(message.bodies()) {
            let revision = self.head() + 1;
            let prev = self.head_hash();
            let hash = entry_hash(&body, &op, &prev, revision);
            self.states.push(tree.unwrap_or_default());
            self.heads.push(hash.clone());
            self.head_keys.push(server_key.clone());
            self.log.push(Entry { body, op, prev, revision, hash, server_key: server_key.clone() });
        }
        let revision = self.head();
        let digest = message.digest();
        for key in keys {
            self.accepted.insert(key, (digest.clone(), revision));
        }
        Ok(Reply::Ack { ids, revision, at: self.signed(revision) })
    }
}

/// Checks each entry's signing key against the key record at the entry's
/// revision. The record starts from the genesis key and takes each rotation
/// in order; each rotation must verify with the log's heads up to the
/// revision before it as the signed heads.
pub fn verify_log_keys(
    note: &str,
    genesis_key: &str,
    rotations: &[Rotation],
    log: &[Entry],
) -> Result<(), ErrorKind> {
    let mut record = vec![KeyRange { key: genesis_key.to_string(), from_revision: 0 }];
    for rotation in rotations {
        // A rotation at revision 0 is never valid: the genesis binds the first
        // key. It is refused before anything counts back from its revision.
        if rotation.revision == 0 {
            return Err(ErrorKind::WrongServerKey);
        }
        verify_rotation(note, &record, &BTreeSet::new(), rotation.revision - 1, rotation)?;
        if rotation.revision > log.len() as u64 + 1 {
            return Err(ErrorKind::WrongServerKey);
        }
        record.push(KeyRange { key: rotation.new_key.clone(), from_revision: rotation.revision });
    }
    for entry in log {
        let statement = HeadStatement {
            doc: note.to_string(),
            revision: entry.revision,
            head: entry.hash.clone(),
            server_key: entry.server_key.clone(),
            sig_valid: true,
        };
        verify_head(note, &record, &BTreeSet::new(), &statement)?;
    }
    Ok(())
}

/// Verifies a log (docs/ot.md, "Verifying a log"): each entry's key against
/// the record from the genesis key and the rotations, then a replay of the
/// signed bodies alone, in log order, which must give the same transformed
/// ops, revisions and hashes. Each body's `batch_size` groups the entries
/// into batches.
pub fn verify_log(
    note: &str,
    genesis_key: &str,
    rotations: &[Rotation],
    initial: &Tree,
    log: &[Entry],
) -> Result<(), String> {
    match replay_log(note, genesis_key, rotations, initial, log, None) {
        Ok(_) => Ok(()),
        Err(ReplayError::Mismatch(e) | ReplayError::TooCostly(e)) => Err(e),
    }
}

/// What a capped replay may spend, over the whole replay: the apply charge
/// of every component it applies, at the base and at the head, as the apply
/// budget charges it (docs/ot.md, The server, item 3.11.3.1); the transform
/// charge of every step, the product of the two ops' weights, as the
/// transform budget charges it (item 3.11.1.1); the canonical bytes of the
/// larger of the base's and the head's trees before each batch, once for
/// each entry of the batch, for a replayer that copies the tree at each
/// apply; and the canonical bytes of the trees it keeps at once (`Kept`).
#[derive(Clone, Copy, Debug)]
pub struct ReplayBudget {
    pub charge: Charge,
    pub transform: Charge,
    pub walked: u64,
    pub max_walked: u64,
    pub held_peak: u64,
    pub max_held: u64,
}

/// Why a replay failed: its cost passed its budget, or the log does not
/// replay.
#[derive(Clone, Debug)]
pub enum ReplayError {
    TooCostly(String),
    Mismatch(String),
}

/// `verify_log`, under a budget for the whole replay, with no TP1 check
/// (an oracle's own check, which applies uncharged). It gives the replay's
/// tree at the last entry. The `.note` reader's replay (a separate app's tests).
#[allow(dead_code)]
pub fn verify_log_capped(
    note: &str,
    genesis_key: &str,
    rotations: &[Rotation],
    initial: &Tree,
    log: &[Entry],
    budget: &mut ReplayBudget,
) -> Result<Tree, ReplayError> {
    replay_log(note, genesis_key, rotations, initial, log, Some(budget))
}

fn replay_log(
    note: &str,
    genesis_key: &str,
    rotations: &[Rotation],
    initial: &Tree,
    log: &[Entry],
    mut budget: Option<&mut ReplayBudget>,
) -> Result<Tree, ReplayError> {
    let mismatch = ReplayError::Mismatch;
    verify_log_keys(note, genesis_key, rotations, log)
        .map_err(|kind| mismatch(format!("keys: {}", kind.as_str())))?;
    let doc = note;
    let mut server = Server::new(doc, genesis_key, initial.clone())
        .map_err(|e| mismatch(format!("the initial tree: {e}")))?;
    // A replay applies no floor and no per-message budget: the bodies were
    // accepted, and the replay must reach the same log whatever the
    // server's policy was. A capped replay bounds the whole replay instead.
    server.budget = None;
    server.apply_budget = None;
    if let Some(b) = budget.as_deref() {
        server.check_tp1 = false;
        server.replay_charge = Some(b.charge);
        server.replay_transform = Some(b.transform);
        // The trees the replay keeps: the head's, and each that a batch names
        // as its base, which the bodies give before the replay starts.
        let mut uses: BTreeMap<u64, u64> = BTreeMap::new();
        let mut i = 0;
        while i < log.len() {
            *uses.entry(log[i].body.base).or_default() += 1;
            i += (log[i].body.batch_size as usize).max(1);
        }
        let head_bytes = tree_bytes(initial) as u64;
        let mut kept = Kept { uses, head_bytes, max_held: b.max_held, ..Kept::default() };
        kept.hold(head_bytes);
        server.kept = Some(kept);
    }
    let mut i = 0;
    while i < log.len() {
        let first = &log[i].body;
        let size = first.batch_size as usize;
        if i + size > log.len() {
            return Err(mismatch(format!("entry {}: its batch runs past the log", i + 1)));
        }
        if let Some(b) = budget.as_deref_mut() {
            // A batch copies its base's tree at each of its ops, and the
            // head's: the larger of the two, once for each entry.
            let kept = server.kept.as_ref().expect("a capped replay keeps its trees");
            let head = kept.head_bytes;
            let base = kept.bytes_at(first.base, server.head()).unwrap_or(0);
            let bytes = base.max(head).saturating_mul(size as u64);
            b.walked = b.walked.saturating_add(bytes);
            if b.walked > b.max_walked {
                return Err(ReplayError::TooCostly(format!(
                    "entry {}: the replay walks over {} bytes of tree",
                    i + 1,
                    b.max_walked
                )));
            }
        }
        let ops = log[i..i + size]
            .iter()
            .map(|e| BatchOp {
                id: e.body.id.clone(),
                op: e.body.op.clone(),
                prov: e.body.prov.clone(),
                time: e.body.time,
                sig_valid: true,
            })
            .collect();
        let message = Message {
            author: first.author.clone(),
            base: first.base,
            base_head: first.base_head.clone(),
            doc: first.doc.clone(),
            ops,
        };
        if message.bodies().iter().zip(&log[i..i + size]).any(|(b, e)| *b != e.body) {
            return Err(mismatch(format!("entry {}: the batch's bodies do not match", i + 1)));
        }
        let reply = server.receive(&message).map_err(mismatch)?;
        if let Some(b) = budget.as_deref_mut() {
            b.charge = server.replay_charge.expect("a capped replay keeps its charge");
            if b.charge.budget.is_some_and(|cap| b.charge.total > cap) {
                return Err(ReplayError::TooCostly(format!(
                    "entry {}: the replay's apply charge passes {}",
                    i + 1,
                    b.charge.budget.unwrap()
                )));
            }
            b.transform = server.replay_transform.expect("a capped replay keeps its transform charge");
            if b.transform.budget.is_some_and(|cap| b.transform.total > cap) {
                return Err(ReplayError::TooCostly(format!(
                    "entry {}: the replay's transform charge passes {}",
                    i + 1,
                    b.transform.budget.unwrap()
                )));
            }
            b.held_peak = server.kept.as_ref().expect("a capped replay keeps its trees").peak;
            if b.held_peak > b.max_held {
                return Err(ReplayError::TooCostly(format!(
                    "entry {}: the replay keeps over {} bytes of trees at once",
                    i + 1,
                    b.max_held
                )));
            }
        }
        match reply {
            Reply::Ack { .. } => {}
            other => return Err(mismatch(format!("entry {}: the replay refuses it: {other:?}", i + 1))),
        }
        // A capped replay checks each batch's entries as it logs them, so a
        // forged log fails at its first bad batch.
        if budget.is_some() {
            for (k, (mine, theirs)) in server.log[i..i + size].iter().zip(&log[i..i + size]).enumerate() {
                let same = mine.body == theirs.body
                    && mine.op == theirs.op
                    && mine.prev == theirs.prev
                    && mine.revision == theirs.revision
                    && mine.hash == theirs.hash;
                if !same {
                    return Err(mismatch(format!("entry {}: the replay gives another entry", i + k + 1)));
                }
            }
        }
        i += size;
    }
    let replayed: Vec<(&Body, &Op, &str, u64, &str)> =
        server.log.iter().map(|e| (&e.body, &e.op, e.prev.as_str(), e.revision, e.hash.as_str())).collect();
    let given: Vec<(&Body, &Op, &str, u64, &str)> =
        log.iter().map(|e| (&e.body, &e.op, e.prev.as_str(), e.revision, e.hash.as_str())).collect();
    if replayed != given {
        return Err(mismatch("the replay gives a different log".to_string()));
    }
    Ok(server.tree().clone())
}

/// One step of a vector's script (docs/ot.md, "Vector files").
#[derive(Clone, Debug)]
pub enum Step {
    /// A local edit, with the `prov` its body carries, if any.
    Edit {
        client: String,
        op: Op,
        prov: Option<Json>,
        time: u64,
    },
    /// The server reads the client's next message. With `sig_valid`
    /// false every op's signature fails, as for a key the server does not
    /// bind to its author. With a `rule`, the host's rule answers it for
    /// every op of this message.
    Receive {
        client: String,
        sig_valid: bool,
        rule: Option<String>,
    },
    Deliver {
        client: String,
        count: u64,
    },
    Disconnect(String),
    Reconnect(String),
    /// A message's wire text, straight to the server.
    Submit(String),
    Floor(u64),
    Rotate(String),
}

#[derive(Clone, Debug)]
enum Down {
    Entry(Entry),
    Reply(Reply),
    Rotate(Rotation),
}

struct InFlight {
    /// The message as sent, kept for a resend.
    sent: Message,
    /// The batch's ops not yet acknowledged, as the client holds them now:
    /// transformed past every remote op received since the send.
    local: Vec<BatchOp>,
}

/// The most `revision-expired` refusals in a row that a client re-bases
/// after; at the next it drops its edits (docs/ot.md, The client, item 10).
pub const MAX_REBASES: u32 = 16;

/// The most components a client puts in one batch after `expired`
/// `revision-expired` refusals in a row: no limit after none, then 4,096,
/// halved at each refusal, and never below one.
pub fn batch_allowance(expired: u32) -> Option<usize> {
    if expired == 0 {
        return None;
    }
    Some((MAX_COMPONENTS >> (expired - 1).min(12)).max(1))
}

struct Client {
    name: String,
    tree: Tree,
    /// The tree at `known` alone, from which a dropped edit is undone.
    known_tree: Tree,
    known: u64,
    known_head: String,
    /// The `revision-expired` refusals in a row since the last ack.
    expired: u32,
    /// The note's server-key record, as the client has learned it.
    keys: Vec<KeyRange>,
    /// Every head the server has stated to this client, by revision.
    heads: BTreeMap<u64, String>,
    in_flight: Option<InFlight>,
    buffer: Vec<BatchOp>,
    online: bool,
    edits: u64,
    up: VecDeque<Message>,
    down: VecDeque<Down>,
}

impl Client {
    /// Checks a server statement of a head against the key record, and
    /// records it. A different head for a revision already seen would be a
    /// `ServerForkProof`.
    fn saw_head(&mut self, doc: &str, revision: u64, at: &ServerHead) -> Result<(), String> {
        let statement = HeadStatement {
            doc: doc.to_string(),
            revision,
            head: at.head.clone(),
            server_key: at.server_key.clone(),
            sig_valid: true,
        };
        verify_head(doc, &self.keys, &BTreeSet::new(), &statement)
            .map_err(|kind| format!("{}: the head of revision {revision}: {}", self.name, kind.as_str()))?;
        match self.heads.get(&revision) {
            Some(seen) if *seen != at.head => {
                Err(format!("{}: a server fork at revision {revision}: {seen} and {}", self.name, at.head))
            }
            _ => {
                self.heads.insert(revision, at.head.clone());
                Ok(())
            }
        }
    }
}

/// The placeholders a scenario's `submit` step may carry while the vector
/// is written, before its hashes are known: `$head:N` is the head of
/// revision `N`, and an `after` of `$digest:K` is the digest of the body of
/// op `K` of the same message. The generator writes the real values into
/// the vector file; a finished vector holds no placeholder.
pub fn substitute_tokens(text: &str, heads: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("$head:") {
        out.push_str(&rest[..start]);
        let digits: String = rest[start + 6..].chars().take_while(|c| c.is_ascii_digit()).collect();
        let revision: usize = digits.parse().unwrap_or(usize::MAX);
        match heads.get(revision) {
            Some(head) => out.push_str(head),
            None => out.push_str(&rest[start..start + 6 + digits.len()]),
        }
        rest = &rest[start + 6 + digits.len()..];
    }
    out.push_str(rest);
    if !out.contains("$digest:") {
        return out;
    }
    let Ok(Json::Object(members)) = super::json::parse(&out) else {
        return out;
    };
    let Some(Json::List(ops)) = members.iter().find(|(k, _)| k == "ops").map(|(_, v)| v.clone()) else {
        return out;
    };
    let bodies: Vec<Option<Json>> = ops.iter().map(|op| op.get("body").cloned()).collect();
    let mut fixed = Vec::new();
    for op in &ops {
        let Json::Object(op_members) = op else {
            fixed.push(op.clone());
            continue;
        };
        let op_members: Vec<(String, Json)> = op_members
            .iter()
            .map(|(k, v)| {
                let Json::Object(body) = v else {
                    return (k.clone(), v.clone());
                };
                if k != "body" {
                    return (k.clone(), v.clone());
                }
                let body: Vec<(String, Json)> = body
                    .iter()
                    .map(|(bk, bv)| match bv {
                        Json::String(s) if bk == "after" && s.starts_with("$digest:") => {
                            let index: usize = s[8..].parse().unwrap_or(usize::MAX);
                            match bodies.get(index) {
                                Some(Some(other)) => (bk.clone(), string(&digest(OP_PREFIX, other))),
                                _ => (bk.clone(), bv.clone()),
                            }
                        }
                        _ => (bk.clone(), bv.clone()),
                    })
                    .collect();
                (k.clone(), Json::Object(body))
            })
            .collect();
        fixed.push(Json::Object(op_members));
    }
    let members: Vec<(String, Json)> = members
        .into_iter()
        .map(|(k, v)| if k == "ops" { (k, Json::List(fixed.clone())) } else { (k, v) })
        .collect();
    Json::Object(members).to_string()
}

/// A client's replica key in the reference: the SHA-256 of its name.
pub fn replica_key(client: &str) -> String {
    hex(&sha256(format!("replica:{client}").as_bytes()))
}

pub struct Outcome {
    pub doc: String,
    pub states: Vec<Tree>,
    pub heads: Vec<String>,
    pub log: Vec<Entry>,
    pub replies: Vec<Reply>,
    pub sent: BTreeMap<String, Vec<Message>>,
    pub keys: Vec<KeyRange>,
    pub rotations: Vec<Rotation>,
    pub tp1_checks: usize,
}

struct World {
    server: Server,
    clients: Vec<Client>,
    replies: Vec<Reply>,
    sent: BTreeMap<String, Vec<Message>>,
    tp1_checks: usize,
}

/// The canonical bytes of `b`'s body with an empty `op` (`"op":[]`), prefix
/// included, as a single-op batch (`after = null`, `batch_size = 1`).
fn single_body_overhead(client: &Client, doc: &str, b: &BatchOp) -> usize {
    let body = Body {
        after: None,
        author: client.name.clone(),
        base: client.known,
        base_head: client.known_head.clone(),
        batch_size: 1,
        doc: doc.to_string(),
        id: b.id.clone(),
        op: Vec::new(),
        prov: b.prov.clone(),
        time: b.time,
    };
    OP_PREFIX.len() + jcs(&body_json(&body)).len()
}

/// How many components from the front of `b.op`, at most `cap`, fit in one
/// single-op body within `MAX_BODY_BYTES`. Returns 0 if any single component
/// of `b.op` passes `MAX_BODY_BYTES` on its own, so an unsendable op is
/// dropped whole rather than sent in part.
fn split_count(client: &Client, doc: &str, b: &BatchOp, cap: usize) -> usize {
    let overhead = single_body_overhead(client, doc, b);
    for c in &b.op {
        if overhead + component_bytes(c) > MAX_BODY_BYTES {
            return 0;
        }
    }
    let mut count = 0;
    let mut used = overhead;
    for c in &b.op {
        if count >= cap {
            break;
        }
        let added = component_bytes(c) + usize::from(count > 0);
        if used + added > MAX_BODY_BYTES {
            break;
        }
        used += added;
        count += 1;
    }
    count
}

/// The bytes `Message::wire` writes around one body, with a 128-hex-digit
/// signature as on the wire (docs/ot.md, The client, item 2.2).
fn signed_op_frame(key: &str) -> usize {
    let body = Body {
        after: None,
        author: String::new(),
        base: 0,
        base_head: String::new(),
        batch_size: 0,
        doc: String::new(),
        id: String::new(),
        op: Vec::new(),
        prov: None,
        time: 0,
    };
    let body_j = body_json(&body);
    let signed = object(vec![
        ("body", body_j.clone()),
        ("replica_key", string(key)),
        ("sig", string(&"0".repeat(128))),
    ]);
    jcs(&signed).len() - jcs(&body_j).len()
}

/// The bytes of a message of no ops on the wire, `{"ops":[]}`.
fn empty_wire_bytes() -> usize {
    jcs(&object(vec![("ops", Json::List(Vec::new()))])).len()
}

/// How many ops at the front of `ops` one batch on `known` carries within the
/// wire reader's byte caps (docs/ot.md, The client, items 2.1 and 2.2): each
/// body, `OP_PREFIX` included, at most `MAX_BODY_BYTES`, and the wire message,
/// with 128-hex-digit signatures, at most `MAX_MESSAGE_BYTES`.
fn fitting(client: &Client, doc: &str, ops: &[BatchOp]) -> usize {
    let frame = signed_op_frame(&replica_key(&client.name));
    let prefix = OP_PREFIX.len();
    let digest_placeholder = "0".repeat(64);
    let mut total = empty_wire_bytes();
    for (at, b) in ops.iter().enumerate() {
        let after = if at > 0 { Some(digest_placeholder.clone()) } else { None };
        let body = Body {
            after,
            author: client.name.clone(),
            base: client.known,
            base_head: client.known_head.clone(),
            batch_size: ops.len() as u64,
            doc: doc.to_string(),
            id: b.id.clone(),
            op: b.op.clone(),
            prov: b.prov.clone(),
            time: b.time,
        };
        let text = jcs(&body_json(&body)).len();
        if prefix + text > MAX_BODY_BYTES {
            return at;
        }
        let size = text + frame + usize::from(at > 0);
        if total + size > MAX_MESSAGE_BYTES {
            return at;
        }
        total += size;
    }
    ops.len()
}

impl World {
    fn client(&mut self, name: &str) -> Result<usize, String> {
        self.clients.iter().position(|c| c.name == name).ok_or_else(|| format!("no client `{name}`"))
    }

    /// The client sends the front of its buffer, at most `MAX_BATCH_OPS`
    /// ops, as one batch, now in flight. A buffered op that transforms left
    /// with no components carries no edit, and is dropped unsent. Every op on
    /// the wire holds at most `MAX_COMPONENTS` components and a body of at
    /// most `MAX_BODY_BYTES`; after a `revision-expired` refusal the batch
    /// holds at most the allowance's components. A front op past its component
    /// cap or (with more than one component) `MAX_BODY_BYTES` is split, its
    /// first components keeping its id, time and `prov` and the rest going
    /// back to the buffer as the next op, with a new id and the same time and
    /// `prov`, unless a single component alone passes `MAX_BODY_BYTES`
    /// (docs/ot.md, The client, items 2.1, 2.2, 2.4 and 10.5). The batch also
    /// stays within `MAX_BODY_BYTES` and `MAX_MESSAGE_BYTES`; a front op that
    /// passes a cap in a batch of its own is dropped along with the buffer,
    /// and the client shows `known_tree`.
    fn send(&mut self, c: usize) {
        let doc = self.server.doc.clone();
        let client = &mut self.clients[c];
        let allowance = batch_allowance(client.expired);
        let mut ops: Vec<BatchOp> = Vec::new();
        let mut rest: Vec<BatchOp> = Vec::new();
        let mut components = 0usize;
        let mut full = false;
        let buffered = std::mem::take(&mut client.buffer);
        for b in buffered {
            if b.op.is_empty() {
                continue;
            }
            if full || ops.len() >= MAX_BATCH_OPS {
                rest.push(b);
                continue;
            }
            let size = b.op.len();
            let over_comp = size > MAX_COMPONENTS;
            let over_allow = allowance.is_some_and(|a| components + size > a);
            let over_body = !over_comp
                && !over_allow
                && size > 1
                && single_body_overhead(client, &doc, &b) - 2 + op_bytes(&b.op) > MAX_BODY_BYTES;
            if !over_comp && !over_allow && !over_body {
                components += size;
                ops.push(b);
                continue;
            }
            full = true;
            if !ops.is_empty() {
                rest.push(b);
                continue;
            }
            let cap = allowance.map_or(MAX_COMPONENTS, |a| a.min(MAX_COMPONENTS));
            let cut = split_count(client, &doc, &b, cap);
            if cut == 0 || cut >= size {
                ops.push(b);
                continue;
            }
            let mut front = b;
            let tail = front.op.split_off(cut);
            client.edits += 1;
            let id = format!("{}-{}", client.name, client.edits);
            let prov = front.prov.clone();
            let time = front.time;
            ops.push(front);
            rest.push(BatchOp { id, op: tail, prov, time, sig_valid: true });
        }
        let mut fit = fitting(client, &doc, &ops);
        if fit == 0 && !ops.is_empty() {
            fit = fitting(client, &doc, &ops[..1]);
            if fit == 0 {
                client.buffer.clear();
                client.expired = 0;
                client.tree = client.known_tree.clone();
                return;
            }
        }
        let overflow = ops.split_off(fit);
        client.buffer = overflow;
        client.buffer.extend(rest);
        if ops.is_empty() {
            return;
        }
        let message = Message {
            author: client.name.clone(),
            base: client.known,
            base_head: client.known_head.clone(),
            doc,
            ops,
        };
        client.in_flight = Some(InFlight { sent: message.clone(), local: message.ops.clone() });
        client.up.push_back(message.clone());
        self.sent.entry(client.name.clone()).or_default().push(message);
    }

    fn broadcast(&mut self, items: &[Down], except: Option<&str>) {
        for client in &mut self.clients {
            if client.online && Some(client.name.as_str()) != except {
                client.down.extend(items.iter().cloned());
            }
        }
    }

    fn edit(&mut self, c: usize, op: Op, prov: Option<Json>, time: u64) -> Result<(), String> {
        let client = &mut self.clients[c];
        if let Some(prov) = &prov {
            check_prov(prov).map_err(|e| format!("{}'s edit: {e}", client.name))?;
        }
        client.tree = apply(&client.tree, &op).map_err(|e| format!("{}'s edit: {e}", client.name))?;
        client.edits += 1;
        client.buffer.push(BatchOp {
            id: format!("{}-{}", client.name, client.edits),
            op,
            prov,
            time,
            sig_valid: true,
        });
        if client.online && client.in_flight.is_none() {
            self.send(c);
        }
        Ok(())
    }

    fn logged_since(&self, head: u64) -> Vec<Down> {
        self.server.log[head as usize..].iter().cloned().map(Down::Entry).collect()
    }

    fn receive(&mut self, c: usize, sig_valid: bool, rule: Option<String>) -> Result<(), String> {
        let name = self.clients[c].name.clone();
        let mut message =
            self.clients[c].up.pop_front().ok_or_else(|| format!("{name} has nothing on its way up"))?;
        if !sig_valid {
            for op in &mut message.ops {
                op.sig_valid = false;
            }
        }
        // The client's message goes over the wire and through the reader.
        let text = message.wire(&replica_key(&name)).to_string();
        let head = self.server.head();
        self.server.rule = rule;
        let reply = self.server.receive_text(&text);
        self.server.rule = None;
        let reply = reply?;
        self.replies.push(reply.clone());
        match &reply {
            Reply::Ack { .. } => {
                let entries = self.logged_since(head);
                self.clients[c].down.push_back(Down::Reply(reply));
                self.broadcast(&entries, Some(&name));
            }
            // A duplicate or an error reply goes to the client alone.
            Reply::Duplicate { .. } | Reply::Error { .. } => {
                self.clients[c].down.push_back(Down::Reply(reply))
            }
        }
        Ok(())
    }

    fn submit(&mut self, text: &str) -> Result<(), String> {
        let head = self.server.head();
        let text = substitute_tokens(text, &self.server.heads);
        let reply = self.server.receive_text(&text)?;
        self.replies.push(reply.clone());
        if let Reply::Ack { .. } = reply {
            let entries = self.logged_since(head);
            self.broadcast(&entries, None);
        }
        Ok(())
    }

    fn rotate(&mut self, new_key: &str) -> Result<(), String> {
        let rotation = self.server.rotate(new_key)?;
        self.broadcast(&[Down::Rotate(rotation)], None);
        Ok(())
    }

    /// The front op of the in-flight batch is logged at `revision`. The
    /// client computes the entry's hash from its own body and op. If it
    /// received a signed head for this revision, the hash must be that head,
    /// and the head must verify under the client's key record. The client
    /// reads nothing from the server's own state.
    fn acknowledge_one(
        &mut self,
        c: usize,
        revision: u64,
        received: Option<ServerHead>,
    ) -> Result<(), String> {
        let doc = self.server.doc.clone();
        let client = &mut self.clients[c];
        if revision != client.known + 1 {
            return Err(format!("{}: revision {revision} after {}", client.name, client.known));
        }
        let in_flight = client.in_flight.as_mut().unwrap();
        let index = in_flight.sent.ops.len() - in_flight.local.len();
        let body = in_flight.sent.bodies().remove(index);
        let front = in_flight.local.remove(0);
        let done = in_flight.local.is_empty();
        let hash = entry_hash(&body, &front.op, &client.known_head, revision);
        if let Some(at) = &received {
            if at.head != hash {
                return Err(format!(
                    "{}: revision {revision} is {} to the client and {} in the signed head",
                    client.name, hash, at.head
                ));
            }
            client.saw_head(&doc, revision, at)?;
        }
        client.known_tree =
            apply_unchecked(&client.known_tree, &front.op).map_err(|e| format!("{}: {e}", client.name))?;
        client.known = revision;
        client.known_head = hash;
        if done {
            client.expired = 0;
            client.in_flight = None;
            if !client.buffer.is_empty() {
                self.send(c);
            }
        }
        Ok(())
    }

    fn deliver(&mut self, c: usize) -> Result<(), String> {
        let doc = self.server.doc.clone();
        let name = self.clients[c].name.clone();
        let down =
            self.clients[c].down.pop_front().ok_or_else(|| format!("{name} has nothing to receive"))?;
        match down {
            Down::Reply(Reply::Ack { ids, revision, at } | Reply::Duplicate { ids, revision, at }) => {
                // The reply acknowledges the batch only if none of it has been
                // acknowledged another way (item 6 of "The client").
                let whole = self.clients[c]
                    .in_flight
                    .as_ref()
                    .is_some_and(|f| f.sent.ids() == ids && f.local.len() == ids.len());
                if whole {
                    let first = revision + 1 - ids.len() as u64;
                    // Only the batch's last revision comes with a signed head.
                    for r in first..=revision {
                        self.acknowledge_one(c, r, if r == revision { Some(at.clone()) } else { None })?;
                    }
                } else {
                    self.clients[c].saw_head(&doc, revision, &at)?;
                }
            }
            Down::Reply(Reply::Error { ids, kind, revision, at }) => {
                // A refusal of the whole in-flight batch (The client, item
                // 10). On `revision-expired` the client re-bases, up to
                // `MAX_REBASES` times in a row: the ops as it now holds
                // them, transformed past the catch-up, take new ids and
                // their original times, go ahead of the buffer, and are sent
                // at once at the revision it knows, which the catch-up has
                // brought up to the refusal's, within the allowance of
                // `batch_allowance`. On a tree cap, `op-too-large`,
                // `block-id-reused`, `bad-signature`, a host rule's kind or
                // `host-rule`, or a re-base past the cap, it drops the batch
                // and its buffer, which was written on top of it, and shows
                // the tree at `known`. Any other error reply counts only for
                // its signed head.
                let whole = self.clients[c]
                    .in_flight
                    .as_ref()
                    .is_some_and(|f| f.sent.ids() == ids && f.local.len() == ids.len());
                self.clients[c].saw_head(&doc, revision, &at)?;
                let dropped = matches!(
                    kind,
                    ErrorKind::TextTooLong
                        | ErrorKind::TooManyNodes
                        | ErrorKind::TooDeep
                        | ErrorKind::TooManyKeys
                        | ErrorKind::TooManyMarks
                        | ErrorKind::TreeTooLarge
                        | ErrorKind::OpTooLarge
                        | ErrorKind::BlockIdReused
                        | ErrorKind::BadSignature
                        | ErrorKind::Host(_)
                        | ErrorKind::HostRule
                );
                let client = &mut self.clients[c];
                if whole && kind == ErrorKind::RevisionExpired && client.expired < MAX_REBASES {
                    client.expired += 1;
                    let in_flight = client.in_flight.take().unwrap();
                    let mut rebased: Vec<BatchOp> = Vec::new();
                    for pending in in_flight.local {
                        client.edits += 1;
                        rebased.push(BatchOp { id: format!("{}-{}", client.name, client.edits), ..pending });
                    }
                    rebased.append(&mut client.buffer);
                    client.buffer = rebased;
                    if client.online {
                        self.send(c);
                    }
                } else if whole && (dropped || kind == ErrorKind::RevisionExpired) {
                    client.in_flight = None;
                    client.buffer.clear();
                    client.expired = 0;
                    client.tree = client.known_tree.clone();
                }
            }
            Down::Rotate(rotation) => {
                let client = &mut self.clients[c];
                let signed_up_to = *client.heads.keys().next_back().unwrap();
                verify_rotation(&doc, &client.keys, &BTreeSet::new(), signed_up_to, &rotation)
                    .map_err(|kind| format!("{name}: a rotation: {}", kind.as_str()))?;
                client.keys.push(KeyRange { key: rotation.new_key, from_revision: rotation.revision });
            }
            Down::Entry(entry) => {
                let client = &mut self.clients[c];
                if let Some(in_flight) = &client.in_flight {
                    if in_flight.local.first().is_some_and(|b| b.id == entry.body.id) {
                        let at =
                            ServerHead { head: entry.hash.clone(), server_key: entry.server_key.clone() };
                        return self.acknowledge_one(c, entry.revision, Some(at));
                    }
                    if in_flight.sent.ops.iter().any(|b| b.id == entry.body.id) {
                        return Err(format!("{name}: {} arrives out of its batch's order", entry.body.id));
                    }
                }
                if entry.revision != client.known + 1 {
                    return Err(format!("{name}: revision {} after {}", entry.revision, client.known));
                }
                let hash = entry_hash(&entry.body, &entry.op, &client.known_head, entry.revision);
                if entry.prev != client.known_head || entry.hash != hash {
                    return Err(format!("{name}: entry {} does not chain from its head", entry.revision));
                }
                let mut state = self.server.states[client.known as usize].clone();
                let mut remote = entry.op.clone();
                let in_flight = client.in_flight.iter_mut().flat_map(|f| f.local.iter_mut());
                for pending in in_flight.chain(client.buffer.iter_mut()) {
                    check_tp1_logged(&state, &remote, &pending.op)?;
                    self.tp1_checks += 1;
                    state = apply_unchecked(&state, &pending.op).unwrap();
                    let next = transform(&remote, &pending.op, Side::Left);
                    pending.op = transform(&pending.op, &remote, Side::Right);
                    remote = next;
                }
                // A logged op is applied without the tree caps: the server
                // held it to them, and the client's pending ops may already
                // be past them, to be refused when the server sees them.
                client.tree = apply_unchecked(&client.tree, &remote).map_err(|e| format!("{name}: {e}"))?;
                client.known_tree =
                    apply_unchecked(&client.known_tree, &entry.op).map_err(|e| format!("{name}: {e}"))?;
                client.known = entry.revision;
                client.known_head = hash.clone();
                client.saw_head(
                    &doc,
                    entry.revision,
                    &ServerHead { head: hash, server_key: entry.server_key },
                )?;
            }
        }
        Ok(())
    }

    fn disconnect(&mut self, c: usize) -> Result<(), String> {
        let client = &mut self.clients[c];
        if !client.online {
            return Err(format!("{} is already offline", client.name));
        }
        client.online = false;
        client.up.clear();
        client.down.clear();
        Ok(())
    }

    /// The catch-up: every entry after the client's `known`, with each
    /// rotation it lacks just before the first entry its new key covers.
    fn reconnect(&mut self, c: usize) -> Result<(), String> {
        let client = &mut self.clients[c];
        if client.online {
            return Err(format!("{} is already online", client.name));
        }
        client.online = true;
        let missing: Vec<&Rotation> = self
            .server
            .rotations
            .iter()
            .filter(|r| !client.keys.iter().any(|k| k.key == r.new_key))
            .collect();
        for revision in client.known + 1..=self.server.head() + 1 {
            for rotation in missing.iter().filter(|r| r.revision == revision) {
                client.down.push_back(Down::Rotate((*rotation).clone()));
            }
            if let Some(entry) = self.server.log.get(revision as usize - 1) {
                client.down.push_back(Down::Entry(entry.clone()));
            }
        }
        if let Some(in_flight) = &client.in_flight {
            let message = in_flight.sent.clone();
            client.up.push_back(message.clone());
            self.sent.entry(client.name.clone()).or_default().push(message);
        } else if !client.buffer.is_empty() {
            self.send(c);
        }
        Ok(())
    }

    /// Every client's tree is its known revision, then its in-flight ops,
    /// then its buffer; its tree at its known revision is the server's
    /// there; and its known head is the server's head there.
    fn check_clients(&self) -> Result<(), String> {
        for client in &self.clients {
            if client.known_head != self.server.heads[client.known as usize] {
                return Err(format!(
                    "{}: its head at revision {} is not the server's",
                    client.name, client.known
                ));
            }
            if client.known_tree != self.server.states[client.known as usize] {
                return Err(format!(
                    "{}: its tree at revision {} is not the server's",
                    client.name, client.known
                ));
            }
            let mut tree = client.known_tree.clone();
            let in_flight = client.in_flight.iter().flat_map(|f| f.local.iter());
            for pending in in_flight.chain(client.buffer.iter()) {
                tree = apply_unchecked(&tree, &pending.op)
                    .map_err(|e| format!("{}: {}: {e}", client.name, pending.id))?;
            }
            if tree != client.tree {
                return Err(format!(
                    "{}: shows {}, and its revision, in-flight ops and buffer give {}",
                    client.name,
                    jcs(&tree_json(&client.tree)),
                    jcs(&tree_json(&tree))
                ));
            }
        }
        Ok(())
    }
}

/// Runs a script from the initial tree, and checks that it ends quiet:
/// every client online, synced, with nothing in flight or queued, and with
/// the server's key record. It then verifies the log by replaying its
/// signed bodies.
pub fn run(
    doc: &str,
    server_key: &str,
    initial: &Tree,
    clients: &[String],
    steps: &[Step],
) -> Result<Outcome, String> {
    let server =
        Server::new(doc, server_key, initial.clone()).map_err(|e| format!("the initial tree: {e}"))?;
    let genesis = server.heads[0].clone();
    let record = server.keys.clone();
    let mut world = World {
        server,
        clients: clients
            .iter()
            .map(|name| Client {
                name: name.clone(),
                tree: initial.clone(),
                known_tree: initial.clone(),
                known: 0,
                known_head: genesis.clone(),
                expired: 0,
                keys: record.clone(),
                heads: BTreeMap::from([(0, genesis.clone())]),
                in_flight: None,
                buffer: Vec::new(),
                online: true,
                edits: 0,
                up: VecDeque::new(),
                down: VecDeque::new(),
            })
            .collect(),
        replies: Vec::new(),
        sent: clients.iter().map(|name| (name.clone(), Vec::new())).collect(),
        tp1_checks: 0,
    };
    for (i, step) in steps.iter().enumerate() {
        let result = match step {
            Step::Edit { client, op, prov, time } => {
                world.client(client).and_then(|c| world.edit(c, op.clone(), prov.clone(), *time))
            }
            Step::Receive { client, sig_valid, rule } => {
                world.client(client).and_then(|c| world.receive(c, *sig_valid, rule.clone()))
            }
            Step::Deliver { client, count } => world.client(client).and_then(|c| {
                if !world.clients[c].online {
                    return Err(format!("{client} is offline"));
                }
                (0..*count).try_for_each(|_| world.deliver(c))
            }),
            Step::Disconnect(client) => world.client(client).and_then(|c| world.disconnect(c)),
            Step::Reconnect(client) => world.client(client).and_then(|c| world.reconnect(c)),
            Step::Submit(text) => world.submit(text),
            Step::Floor(floor) => {
                world.server.floor = *floor;
                Ok(())
            }
            Step::Rotate(key) => world.rotate(key),
        };
        result.and_then(|()| world.check_clients()).map_err(|e| format!("step {i}: {e}"))?;
    }
    for client in &world.clients {
        let quiet = client.online
            && client.up.is_empty()
            && client.down.is_empty()
            && client.in_flight.is_none()
            && client.buffer.is_empty()
            && client.known == world.server.head()
            && client.tree == *world.server.tree()
            && client.keys == world.server.keys;
        if !quiet {
            return Err(format!("{} does not end synced and quiet", client.name));
        }
    }
    verify_log(doc, server_key, &world.server.rotations, initial, &world.server.log)?;
    Ok(Outcome {
        doc: doc.to_string(),
        tp1_checks: world.tp1_checks + world.server.tp1_checks,
        states: world.server.states,
        heads: world.server.heads,
        log: world.server.log,
        replies: world.replies,
        sent: world.sent,
        keys: world.server.keys,
        rotations: world.server.rotations,
    })
}
