//! Writes the lab's edits back into a record file: the `set: { ... }` of one preset's patch row, changed in place.
//!
//! Text editing, not a re-serialisation, so the file's comments, order and layout stay: a key already in the row gets its value
//! replaced, a new key is appended at the end of the row's `set` map. Generic over the row's kind and id and over the keys
//! (the lab's table names them); it knows nothing of weather.

/// `value` as record-file text: a float always with a point (`600.0`, `0.15`).
pub fn float_text(value: f32) -> String {
    let s = format!("{value}");
    if s.contains(['.', 'e', 'E', 'n', 'i']) { s } else { format!("{s}.0") }
}

/// `id` as record-file text (a quoted string).
pub fn string_text(value: &str) -> String {
    format!("\"{value}\"")
}

/// `text` with each `(key, value)` set in the `set: { ... }` map of the `patch(kind: "<kind>", id: "<id>", ...)` row (values
/// are record-file text). `Err` when the row or its `set` map is not there.
pub fn set_in_patch(text: &str, kind: &str, id: &str, entries: &[(&str, String)]) -> Result<String, String> {
    let head = format!("patch(kind: \"{kind}\", id: \"{id}\"");
    let start = text
        .match_indices(&head)
        .map(|(i, _)| i)
        .find(|&i| line_start(text, i).trim().is_empty())
        .ok_or_else(|| format!("no `{head}` row"))?;
    let open = start + text[start..].find("set: {").ok_or_else(|| format!("`{head}` has no `set` map"))? + "set: {".len();
    let close = open + text[open..].find('}').ok_or_else(|| format!("`{head}`: the `set` map is not closed"))?;
    let mut body = text[open..close].to_owned();
    for (key, value) in entries {
        let quoted = format!("\"{key}\"");
        if let Some(at) = body.find(&quoted) {
            let after = at + quoted.len();
            let colon = after + body[after..].find(':').ok_or_else(|| format!("`{key}` has no value"))? + 1;
            let from = colon + (body[colon..].len() - body[colon..].trim_start().len());
            let to = value_end(&body, from);
            body.replace_range(from..to, value);
        } else {
            let end = body.trim_end().len();
            let comma = if body[..end].ends_with(',') || body[..end].trim().is_empty() { "" } else { "," };
            body.insert_str(end, &format!("{comma} {quoted}: {value},"));
        }
    }
    Ok(format!("{}{}{}", &text[..open], body, &text[close..]))
}

/// The start of the line that holds byte `at`, as the text from there to `at`.
fn line_start(text: &str, at: usize) -> &str {
    let from = text[..at].rfind('\n').map_or(0, |i| i + 1);
    &text[from..at]
}

/// Where the value that starts at `from` ends: after its closing quote, or before the next `,` / `}` / line end.
fn value_end(body: &str, from: usize) -> usize {
    let rest = &body[from..];
    if let Some(inner) = rest.strip_prefix('"') {
        return from + 1 + inner.find('"').map_or(inner.len(), |i| i + 1);
    }
    from + rest.find([',', '}', '\n']).unwrap_or(rest.len()).min(rest.trim_end().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "// head comment\n[\n  // the first one\n  patch(kind: \"k.row\", id: \"mod/a\", set: {\n    \"x.one\": 1.0, \"x.two\": \"mod/old\", // keep\n    \"x.three\": 3.5,\n  }),\n  patch(kind: \"k.row\", id: \"mod/b\", set: { \"x.one\": 9.0 }),\n]\n";

    #[test]
    fn a_value_is_replaced_in_place_and_a_new_key_is_appended() {
        let out = set_in_patch(FILE, "k.row", "mod/a", &[("x.one", float_text(2.0)), ("x.two", string_text("mod/new")), ("x.four", float_text(0.25))]).unwrap();
        assert!(out.contains("\"x.one\": 2.0, \"x.two\": \"mod/new\", // keep"), "{out}");
        assert!(out.contains("\"x.three\": 3.5,"), "{out}");
        assert!(out.contains("\"x.four\": 0.25,\n  }),"), "{out}");
        assert!(out.starts_with("// head comment\n[\n  // the first one\n"), "comments stay");
        assert!(out.contains("id: \"mod/b\", set: { \"x.one\": 9.0 }"), "the other row is untouched");
    }

    #[test]
    fn a_one_line_row_takes_a_new_key_and_floats_keep_their_point() {
        let out = set_in_patch(FILE, "k.row", "mod/b", &[("x.two", float_text(600.0))]).unwrap();
        assert!(out.contains("set: { \"x.one\": 9.0, \"x.two\": 600.0, })"), "{out}");
        assert_eq!((float_text(600.0), float_text(0.15), float_text(-2.0)), ("600.0".to_owned(), "0.15".to_owned(), "-2.0".to_owned()));
    }

    #[test]
    fn a_missing_row_is_an_error_and_a_commented_row_is_not_matched() {
        assert!(set_in_patch(FILE, "k.row", "mod/zzz", &[]).is_err());
        let commented = "// patch(kind: \"k.row\", id: \"mod/a\", set: { \"x\": 1.0 }),\n";
        assert!(set_in_patch(commented, "k.row", "mod/a", &[]).is_err());
    }
}
