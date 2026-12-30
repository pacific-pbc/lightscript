/// The shared style-value parity table (tests/dom_membrane/style-values.txt):
/// one reader for both engines' tests, so their row formats cannot drift.
/// Each row is `property<TAB>value<TAB>1|0`, `1` when the engine takes the
/// value and `0` when it refuses it; `#` comments and blank lines are
/// skipped. A `"` or a `\` in a row is refused: the rows are pasted into JS
/// and lsc string literals, which would read either differently.
pub struct StyleValueRow {
    pub property: String,
    pub value: String,
    pub ok: bool,
}

pub fn read() -> Vec<StyleValueRow> {
    let mut rows = Vec::new();
    for line in include_str!("../dom_membrane/style-values.txt").lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        assert!(fields.len() == 3, "a style-values row is exactly three tab-separated fields: {line:?}");
        let property = fields[0];
        let value = fields[1];
        let ok = match fields[2] {
            "1" => true,
            "0" => false,
            other => panic!("a style-values row's flag is exactly 0 or 1, not {other:?}: {line:?}"),
        };
        assert!(!property.is_empty(), "a style-values row's property is non-empty: {line:?}");
        assert!(
            property == "object-fit" || property == "object-position" || property == "touch-action",
            "a style-values row's property is object-fit, object-position or touch-action: {line:?}"
        );
        assert!(
            !property.contains('"')
                && !property.contains('\\')
                && !value.contains('"')
                && !value.contains('\\'),
            "a style-values row takes no quote or backslash (rows are pasted into string literals): {line:?}"
        );
        rows.push(StyleValueRow { property: property.to_string(), value: value.to_string(), ok });
    }
    rows
}
