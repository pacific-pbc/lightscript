//! The vectors program of lib/ot (lib/ot/tests/main.lsc), run natively one
//! part per test (tests/ot_lsc_common/mod.rs). The tests share one build of
//! the program, which runs the part that its argument names. Each part must
//! print exactly its share of the lines the whole program must print, then
//! its tally. tests/ot_lsc.rs runs the error vectors, and checks that the
//! parts are the program's and print every line.

#[path = "support/ci.rs"]
mod ci;

#[allow(dead_code)]
mod ot;
mod ot_lsc_common;

use ot_lsc_common::run_native_part;

/// Each scenario must end quiet, match its `expected` exactly (compared as
/// JCS text), pass the per-step client checks, and verify by a replay of
/// its signed bodies.
#[test]
fn the_scenario_vectors_pass_through_lib_ot() {
    run_native_part("scenarioPart");
}

/// That the limit vectors are the limits lib/ot keeps, and the limit
/// vectors on inserted units, components, text units, depth, and nodes at
/// the limit.
#[test]
fn the_limit_vectors_pass_through_lib_ot() {
    run_native_part("limitPart");
}

/// The limit vector on nodes over the limit.
#[test]
fn the_nodes_over_limit_vector_passes_through_lib_ot() {
    run_native_part("limitNodesPart");
}

/// The wire vectors, and that they are the wire limits lib/ot keeps.
#[test]
fn the_wire_vectors_pass_through_lib_ot() {
    run_native_part("wirePart");
}

/// The canonical-bytes, server-key, server-fork, kept-proof,
/// rotation-proof, shared-proof and log vectors.
#[test]
fn the_proof_vectors_pass_through_lib_ot() {
    run_native_part("proofPart");
}

/// The tampered-log check, the error kinds, the unit, mark, Markdown and
/// transform cases, and the reviewer's attacks.
#[test]
fn the_model_cases_pass_through_lib_ot() {
    run_native_part("modelPart");
}

/// The checks of the TP1 property test on the first of the reference's
/// 5,000 random pairs.
#[test]
fn the_first_random_pairs_pass_their_checks_through_lib_ot() {
    run_native_part("randomChecksPart");
}

/// The checks of the TP1 property test on the other random pairs, and the
/// outputs of all 5,000, which must be the reference's.
#[test]
fn the_random_pairs_give_the_references_digest_through_lib_ot() {
    run_native_part("randomPart");
}

/// The client's and the server's own cases: revision-expired, refusals, a
/// batch within the wire's byte caps, forks, the server's op checks and the
/// readers.
#[test]
fn the_client_and_server_cases_pass_through_lib_ot() {
    run_native_part("clientPart");
}

/// The author-fork vectors, and the reader, histories, batch and
/// transformed cases.
#[test]
fn the_author_fork_cases_pass_through_lib_ot() {
    run_native_part("authorPart");
}

/// The limit vectors on keys, marks, values and tree, genesis and batch
/// bytes.
#[test]
fn the_key_and_size_limit_vectors_pass_through_lib_ot() {
    run_native_part("limitKeysPart");
}

/// The limit vectors on transformed bytes and the apply charge.
#[test]
fn the_transformed_bytes_limit_vectors_pass_through_lib_ot() {
    run_native_part("limitBytesPart");
}

/// The client's restores, and the server's key rotations and shared proofs.
#[test]
fn the_restore_and_rotation_cases_pass_through_lib_ot() {
    run_native_part("restorePart");
}

/// The author-fork chain, field, forgotten-in-chain and author-fork cases.
#[test]
fn the_author_fork_chain_cases_pass_through_lib_ot() {
    run_native_part("authorChainPart");
}

/// The client ids, the note binding and the log keys.
#[test]
fn the_client_id_and_key_cases_pass_through_lib_ot() {
    run_native_part("keysPart");
}
