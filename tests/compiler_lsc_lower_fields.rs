//! Every `mut` field of lsc's `Lowering` (compiler/lsc/lower.lsc) is one
//! the jobs of a split lowering cannot lose (compiler/lsc/lower_jobs.lsc): each job
//! lowers its functions from a copy of the stage's start, so a field one
//! function writes and a later one reads must either start afresh at each
//! function (`startFunction`) or be joined back in order (`mergeJob`).
//! Otherwise a split would drop what an earlier job wrote, and the bytes
//! would depend on where the jobs fall: an earlier `tasked` was such a field until it was merged. A new `mut`
//! field fails here until it is one of those, or is listed below with why neither is needed.
//!
//! A reset is enough only while no serial code after a split stage reads a
//! per-function field the stage left, except to overwrite it, as is so
//! today. This test can't see that; n9's `lsc_lower_jobs_change_nothing`
//! compares the bytes.

#[path = "support/comments.rs"]
mod comments;

use std::path::PathBuf;

fn source(path: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

/// The lines of the top-level item that starts with `header`, up to the
/// next line at column 0 that is neither blank nor a comment.
fn item<'a>(text: &'a str, header: &str) -> Vec<&'a str> {
    let mut lines = text.lines().skip_while(|line| !line.starts_with(header));
    let first = lines.next().unwrap_or_else(|| panic!("no `{header}`"));
    let mut out = vec![first];
    out.extend(
        // A header the formatter wrapped ends with `):` or `) -> T:` at
        // the margin; the body follows it.
        lines.take_while(|line| {
            line.is_empty() || line.starts_with(' ') || line.starts_with(')') || comments::is_comment(line)
        }),
    );
    out
}

/// Whether `line` assigns `l.<field>` as a whole: `now l.<field> = ...`.
fn assigns(line: &str, field: &str) -> bool {
    let target = format!("now l.{field} =");
    line.trim_start().starts_with(&target)
}

/// Whether `line` puts a joined `l.<field>` back: an assignment of
/// anything but the empty value that `mergeJob` takes a field out with.
fn joins(line: &str, field: &str) -> bool {
    let value = line.trim_start().strip_prefix(&format!("now l.{field} =")).map(str::trim);
    value.is_some_and(|value| value != "[]" && !(value.starts_with("Map<") && value.ends_with(">()")))
}

#[test]
fn each_mut_lowering_field_starts_afresh_or_is_merged() {
    // Neither reset nor merged, and why that is safe.
    let exempt: &[(&str, &str)] = &[
        ("ops", "each function's ops are taken out of the lowering when it ends (`takeOps`)"),
        (
            "instance_naming",
            "pure memoization cache of `canonicalTypeArgDigest` over immutable `facts.env` and `facts.sigs`; each split job warms its own copy with identical results",
        ),
    ];
    let lower = source("compiler/lsc/lower.lsc");
    let jobs = source("compiler/lsc/lower_jobs.lsc");
    let fields: Vec<&str> = item(&lower, "struct Lowering:")
        .iter()
        .filter_map(|line| line.strip_prefix("  mut "))
        .filter_map(|rest| rest.split(':').next())
        .collect();
    assert!(fields.len() > 20, "found only {fields:?} in `struct Lowering`");
    let start = item(&jobs, "fn startFunction(");
    let merge = item(&jobs, "fn mergeJob(");
    let mut lost = Vec::new();
    for field in &fields {
        let reset = start.iter().any(|line| assigns(line, field));
        let merged = merge.iter().any(|line| joins(line, field));
        let listed = exempt.iter().any(|(name, _)| name == field);
        if !reset && !merged && !listed {
            lost.push(*field);
        }
    }
    assert!(
        lost.is_empty(),
        "`Lowering`'s mut fields {lost:?} are neither set in lower_jobs.lsc's `startFunction` nor \
         joined in its `mergeJob`, so a split lowering would lose what one job writes for a later \
         one: reset each per function, join it in `mergeJob` (and `JobDone`), or list it here with \
         why neither is needed"
    );
    for (name, _) in exempt {
        assert!(fields.contains(name), "`{name}` is listed here but is no longer a mut field of `Lowering`");
    }
}
