//! The first line of each edit `lsc fix` prints, with the rules that wrote
//! it: the suites that pin one route's tags compare these lines
//! word for word, without the summary or a block's `-` and `+` lines.
//! .cargo/config.toml sets `LSC_FIX_LOG=off` for the tests, so each edit
//! is on standard error.

/// The first line of each edit of `file` in `said`: a changed line,
/// ``<file>:<n>: `old` -> `new` ``, or a block's head, `<file>:<n>:`, each
/// with its `  [rule, ...]` where a rule wrote it.
pub fn edit_heads<'a>(said: &'a str, file: &str) -> Vec<&'a str> {
    said.lines()
        .filter(|l| {
            l.strip_prefix(file)
                .and_then(|r| r.strip_prefix(':'))
                .and_then(|r| r.split_once(':'))
                .is_some_and(|(n, rest)| {
                    !n.is_empty()
                        && n.bytes().all(|b| b.is_ascii_digit())
                        && (rest.is_empty() || rest.starts_with(" `") || rest.starts_with("  ["))
                })
        })
        .collect()
}
