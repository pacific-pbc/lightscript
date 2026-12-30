//! The node target for the vectors program of lib/ot, one part per test
//! (tests/ot_lsc_common/mod.rs): each part, with the vector files as
//! literals, must either build for node and print exactly what it prints
//! natively, or fail cleanly with "not yet on the node target".
//! tests/ot_lsc.rs runs the error vectors and prints the blockers.

#[path = "support/ci.rs"]
mod ci;

#[allow(dead_code)]
mod ot;
mod ot_lsc_common;

use ot_lsc_common::run_node_part;

#[test]
fn the_scenario_vectors_run_on_node() {
    run_node_part("scenarioPart");
}

#[test]
fn the_limit_vectors_run_on_node() {
    run_node_part("limitPart");
}

#[test]
fn the_nodes_over_limit_vector_runs_on_node() {
    run_node_part("limitNodesPart");
}

#[test]
fn the_wire_vectors_run_on_node() {
    run_node_part("wirePart");
}

#[test]
fn the_proof_vectors_run_on_node() {
    run_node_part("proofPart");
}

#[test]
fn the_model_cases_run_on_node() {
    run_node_part("modelPart");
}

#[test]
fn the_first_random_pairs_pass_their_checks_on_node() {
    run_node_part("randomChecksPart");
}

#[test]
fn the_random_pairs_give_the_references_digest_on_node() {
    run_node_part("randomPart");
}

#[test]
fn the_client_and_server_cases_run_on_node() {
    run_node_part("clientPart");
}

#[test]
fn the_author_fork_cases_run_on_node() {
    run_node_part("authorPart");
}

#[test]
fn the_key_and_size_limit_vectors_run_on_node() {
    run_node_part("limitKeysPart");
}

#[test]
fn the_transformed_bytes_limit_vectors_run_on_node() {
    run_node_part("limitBytesPart");
}

#[test]
fn the_restore_and_rotation_cases_run_on_node() {
    run_node_part("restorePart");
}

#[test]
fn the_author_fork_chain_cases_run_on_node() {
    run_node_part("authorChainPart");
}

#[test]
fn the_client_id_and_key_cases_run_on_node() {
    run_node_part("keysPart");
}
