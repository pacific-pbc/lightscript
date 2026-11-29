//! The programs that tests/compiler_lsc2_n9.rs's scheduled comparison
//! builds with `lsc2 --scheduled`, and that
//! tests/compiler_lsc2_checked_runs.rs builds again with the checked heap, so the two hold the same
//! list.

/// The programs, by path in the repository: two recursions that cross
/// many 8 KiB stack segments (`deep-recursion`, 100,000 frames, and
/// `eq-deep-recursion`), and programs that allocate and release, call
/// the strings, maps, bytes and io units, write through the print
/// unit's `lsc.write_line`, read their arguments and environment, and
/// end with each kind of status. services.lsc's requests go to each
/// service's runner task through runtime/services.lsc, and
/// `task-shared-buffers`'s tasks count the same lists on every worker
/// at once, `task-shared-grow` pushes on a list whose buffer another task
/// drops at about the same time, `task-shared-map` writes to and
/// removes from maps and sets whose tables another task drops at about the
/// same time, in a 12 MiB heap, `channel-drops` drops channels
/// with lists still queued,
/// `channel-discards` discards such channels that calls return,
/// `channel-fallbacks` gives a map's `getOr` new channels as fallbacks,
/// `frees-closure-tasks` drops the closures that task packets hold,
/// `deep-drop` drops trees 300,000 deep, `handle-drain` checks that a list
/// of listeners dropped on one task has closed them when the drop returns,
/// while other tasks drain lists of lists, `head-handles` uses services,
/// channels and maps that a `:=` head bound after their places were
/// replaced, `rest-locals-waits` calls a rest
/// parameter through a name that a list `<=` binds, and `task-results`
/// starts tasks whose handles no code reads.
pub const SCHEDULED: &[&str] = &[
    "tests/programs/deep-recursion.lsc",
    "tests/programs/eq-deep-recursion.lsc",
    "tests/programs/errors-bubble.lsc",
    "tests/programs/json-tree.lsc",
    "tests/programs/list-sorted.lsc",
    "tests/programs/log-bytes-offset.lsc",
    "tests/programs/m17-closures.lsc",
    "tests/programs/m20-map-pairs.lsc",
    "tests/programs/m22-capabilities.lsc",
    "tests/programs/m22-interfaces.lsc",
    "tests/programs/m23-string-methods.lsc",
    "tests/programs/m24-floats.lsc",
    "tests/programs/m25-iterators.lsc",
    "tests/programs/m26-json.lsc",
    "tests/programs/many-pushes.lsc",
    "tests/programs/node-main-error.lsc",
    "tests/programs/node-main-status.lsc",
    "tests/compiler_lsc2_n9/bytes.lsc",
    "tests/compiler_lsc2_n9/channel-discards.lsc",
    "tests/compiler_lsc2_n9/channel-drops.lsc",
    "tests/compiler_lsc2_n9/channel-fallbacks.lsc",
    "tests/compiler_lsc2_n9/deep-drop.lsc",
    "tests/compiler_lsc2_n9/environment.lsc",
    "tests/compiler_lsc2_n9/file-calls.lsc",
    "tests/compiler_lsc2_n9/frees-closure-tasks.lsc",
    "tests/compiler_lsc2_n9/frees.lsc",
    "tests/compiler_lsc2_n9/generators.lsc",
    "tests/compiler_lsc2_n9/handle-drain.lsc",
    "tests/compiler_lsc2_n9/head-handles.lsc",
    "tests/compiler_lsc2_n9/log-calls.lsc",
    "tests/compiler_lsc2_n9/main-union.lsc",
    "tests/compiler_lsc2_n9/maps.lsc",
    "tests/compiler_lsc2_n9/narrowed-calls.lsc",
    "tests/compiler_lsc2_n9/narrowed-interfaces.lsc",
    "tests/compiler_lsc2_n9/print-lines.lsc",
    "tests/compiler_lsc2_n9/rest-locals-waits.lsc",
    "tests/compiler_lsc2_n9/services.lsc",
    "tests/compiler_lsc2_n9/string-stop.lsc",
    "tests/compiler_lsc2_n9/task-results.lsc",
    "tests/compiler_lsc2_n9/task-shared-buffers.lsc",
    "tests/compiler_lsc2_n9/task-shared-grow.lsc",
    "tests/compiler_lsc2_n9/task-shared-map.lsc",
    "tests/compiler_lsc2_n9/then-drops.lsc",
    "tests/compiler_lsc2_n9/text-calls.lsc",
    "tests/compiler_lsc2_n9/waited-calls.lsc",
];
