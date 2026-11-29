//! Test-only support for tests/ot_vectors.rs. The JSON reader, SHA-256 and
//! RFC 8785 JCS writer are the ones tests/crdt_vectors.rs uses.
#[allow(dead_code)]
#[path = "../crdt/reference.rs"]
pub mod crdt_reference;
#[allow(dead_code)]
#[path = "../crdt/json.rs"]
pub mod json;
pub mod reference;
