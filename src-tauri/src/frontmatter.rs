//! YAML frontmatter handling that preserves everything it does not touch.
//!
//! Records are Markdown files that start with a `---` fenced YAML block. Edits are applied
//! *textually*, one top-level key at a time: the lines of an edited key are replaced, every
//! other line (unknown keys, comments, ordering, quoting style) and the Markdown body stay
//! byte-for-byte identical. This is what lets users, Obsidian and agents edit the same files.

use anyhow::{anyhow, Result};
use serde_json::{Map, Value};

/// A file split into its frontmatter and body.
#[derive(Debug, Clone)]
pub struct Split<'a> {
    /// Raw YAML between the fences (without the fences), `None` if the file has no frontmatter.
    pub yaml: Option<&'a str>,
    /// Everything after the closing fence (or the whole file without frontmatter).
    pub body: &'a str,
    /// Line ending used by the file.
    pub newline: &'static str,
}

fn detect_newline(s: &str) -> &'static str {
    if s.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Split a document into frontmatter and body. A UTF-8 BOM is tolerated.
pub fn split(content: &str) -> Split<'_> {
    let newline = detect_newline(content);
    let text = content.strip_prefix('\u{feff}').unwrap_or(content);
    let first_end = text.find('\n');
    let first_line = first_end.map(|i| &text[..i]).unwrap_or(text).trim_end_matches('\r');
    if first_line != "---" {
        return Split { yaml: None, body: text, newline };
    }
    let yaml_start = first_end.map(|i| i + 1).unwrap_or(text.len());
    let mut pos = yaml_start;
    while pos <= text.len() {
        let end = text[pos..].find('\n').map(|i| pos + i);
        let line = match end {
            Some(e) => &text[pos..e],
            None => &text[pos..],
        };
        let trimmed = line.trim_end_matches('\r');
        if trimmed == "---" || trimmed == "..." {
            let yaml = &text[yaml_start..pos];
            let body = match end {
                Some(e) => &text[e + 1..],
                None => "",
            };
            return Split { yaml: Some(yaml), body, newline };
        }
        match end {
            Some(e) => pos = e + 1,
            None => break,
        }
    }
    // Unterminated frontmatter: treat the whole file as body so nothing is lost.
    Split { yaml: None, body: text, newline }
}

/// Parse frontmatter YAML into a JSON object. Non-object YAML is an error.
pub fn parse_yaml(yaml: &str) -> Result<Map<String, Value>> {
    if yaml.trim().is_empty() {
        return Ok(Map::new());
    }
    let value: serde_yaml::Value = serde_yaml::from_str(yaml).map_err(|e| anyhow!("invalid YAML frontmatter: {e}"))?;
    let json = yaml_to_json(value);
    match json {
        Value::Object(map) => Ok(map),
        Value::Null => Ok(Map::new()),
        _ => Err(anyhow!("frontmatter must be a YAML mapping")),
    }
}

fn yaml_to_json(v: serde_yaml::Value) -> Value {
    match v {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(b) => Value::Bool(b),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::from(i)
            } else if let Some(u) = n.as_u64() {
                Value::from(u)
            } else {
                n.as_f64().map(Value::from).unwrap_or(Value::Null)
            }
        }
        serde_yaml::Value::String(s) => Value::String(s),
        serde_yaml::Value::Sequence(seq) => Value::Array(seq.into_iter().map(yaml_to_json).collect()),
        serde_yaml::Value::Mapping(m) => {
            let mut out = Map::new();
            for (k, v) in m {
                let key = match k {
                    serde_yaml::Value::String(s) => s,
                    other => serde_yaml::to_string(&other).unwrap_or_default().trim().to_string(),
                };
                out.insert(key, yaml_to_json(v));
            }
            Value::Object(out)
        }
        serde_yaml::Value::Tagged(t) => yaml_to_json(t.value),
    }
}

/// Serialize one `key: value` block as YAML lines (without trailing newline).
pub fn render_key(key: &str, value: &Value) -> Result<String> {
    let mut m = serde_yaml::Mapping::new();
    let yv: serde_yaml::Value = serde_yaml::to_value(value)?;
    m.insert(serde_yaml::Value::String(key.to_string()), yv);
    let s = serde_yaml::to_string(&m)?;
    Ok(s.trim_end_matches('\n').to_string())
}

/// Is this line the start of a top-level key? Returns the key.
fn top_level_key(line: &str) -> Option<String> {
    let l = line.trim_end_matches('\r');
    let first = l.chars().next()?;
    if first.is_whitespace() || first == '#' || first == '-' {
        return None;
    }
    if let Some(rest) = l.strip_prefix('"') {
        let end = rest.find('"')?;
        let after = &rest[end + 1..];
        return after.trim_start().starts_with(':').then(|| rest[..end].to_string());
    }
    if let Some(rest) = l.strip_prefix('\'') {
        let end = rest.find('\'')?;
        let after = &rest[end + 1..];
        return after.trim_start().starts_with(':').then(|| rest[..end].to_string());
    }
    let colon = l.find(':')?;
    let after = &l[colon + 1..];
    if !(after.is_empty() || after.starts_with(' ') || after.starts_with('\t')) {
        return None;
    }
    Some(l[..colon].trim().to_string())
}

/// Locate `[start, end)` line ranges of each top-level key block.
fn key_blocks(lines: &[&str]) -> Vec<(String, usize, usize)> {
    let mut blocks: Vec<(String, usize, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(key) = top_level_key(line) {
            if let Some(last) = blocks.last_mut() {
                last.2 = i;
            }
            blocks.push((key, i, lines.len()));
        } else {
            let t = line.trim_end_matches('\r');
            let is_continuation = t.is_empty() || t.starts_with(char::is_whitespace) || t.starts_with('-');
            if !is_continuation {
                // A top-level comment or stray line ends the previous block.
                if let Some(last) = blocks.last_mut() {
                    if last.2 == lines.len() {
                        last.2 = i;
                    }
                }
            }
        }
    }
    // Do not swallow trailing blank lines into a block.
    for b in blocks.iter_mut() {
        while b.2 > b.1 + 1 && lines[b.2 - 1].trim().is_empty() {
            b.2 -= 1;
        }
    }
    blocks
}

/// Apply changes to a document's frontmatter. `Value::Null` removes a key.
/// Untouched lines are preserved exactly; new keys are appended at the end of the block.
/// If `new_body` is given, the body is replaced.
pub fn patch(content: &str, changes: &Map<String, Value>, new_body: Option<&str>) -> Result<String> {
    let sp = split(content);
    let nl = sp.newline;
    let yaml = sp.yaml.unwrap_or("");
    // Validate the existing YAML first: patching a broken block could make it worse.
    if sp.yaml.is_some() {
        parse_yaml(yaml)?;
    }
    let raw_lines: Vec<&str> = if yaml.is_empty() {
        Vec::new()
    } else {
        yaml.trim_end_matches('\n').split('\n').collect()
    };
    let blocks = key_blocks(&raw_lines);
    let mut out: Vec<String> = raw_lines.iter().map(|l| l.trim_end_matches('\r').to_string()).collect();
    // Replace or remove existing keys, from the bottom up so indices stay valid.
    let mut sorted = blocks.clone();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    let mut handled = std::collections::HashSet::new();
    for (key, start, end) in &sorted {
        if let Some(v) = changes.get(key) {
            handled.insert(key.clone());
            if v.is_null() {
                out.splice(*start..*end, std::iter::empty());
            } else {
                let rendered = render_key(key, v)?;
                out.splice(*start..*end, rendered.split('\n').map(str::to_string));
            }
        }
    }
    // Append keys that did not exist yet (before trailing blank lines).
    let mut insert_at = out.len();
    while insert_at > 0 && out[insert_at - 1].trim().is_empty() {
        insert_at -= 1;
    }
    for (key, v) in changes {
        if handled.contains(key) || v.is_null() {
            continue;
        }
        let rendered = render_key(key, v)?;
        let new_lines: Vec<String> = rendered.split('\n').map(str::to_string).collect();
        let n = new_lines.len();
        out.splice(insert_at..insert_at, new_lines);
        insert_at += n;
    }
    let body = new_body.unwrap_or(sp.body);
    let mut result = String::new();
    result.push_str("---");
    result.push_str(nl);
    for l in &out {
        result.push_str(l);
        result.push_str(nl);
    }
    result.push_str("---");
    result.push_str(nl);
    if new_body.is_some() {
        let b = body.replace("\r\n", "\n");
        let b = if nl == "\r\n" { b.replace('\n', "\r\n") } else { b };
        result.push_str(&b);
    } else {
        result.push_str(body);
    }
    // Sanity check: the result must still parse.
    let check = split(&result);
    parse_yaml(check.yaml.unwrap_or(""))?;
    Ok(result)
}

/// Build a new document from ordered fields and a body.
pub fn compose(fields: &Map<String, Value>, body: &str) -> Result<String> {
    let mut s = String::from("---\n");
    for (k, v) in fields {
        if v.is_null() {
            continue;
        }
        s.push_str(&render_key(k, v)?);
        s.push('\n');
    }
    s.push_str("---\n");
    if !body.is_empty() {
        if !body.starts_with('\n') {
            s.push('\n');
        }
        s.push_str(body);
        if !body.ends_with('\n') {
            s.push('\n');
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DOC: &str = "---\nid: task-1\n# owner comment\ntitle: Fix it\ncustom_field: keep me\ntags:\n  - a\n  - b\nstatus: todo\n---\n\n# Body\n\nKeep this text.\n";

    fn ch(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn split_and_parse() {
        let sp = split(DOC);
        let fm = parse_yaml(sp.yaml.unwrap()).unwrap();
        assert_eq!(fm["title"], "Fix it");
        assert_eq!(fm["tags"], json!(["a", "b"]));
        assert!(sp.body.contains("Keep this text."));
    }

    #[test]
    fn patch_preserves_unknown_fields_comments_and_body() {
        let out = patch(DOC, &ch(json!({"status": "done"})), None).unwrap();
        assert!(out.contains("status: done"));
        assert!(out.contains("# owner comment"));
        assert!(out.contains("custom_field: keep me"));
        assert!(out.contains("Keep this text."));
        assert_eq!(out.replace("status: done", "status: todo"), DOC);
    }

    #[test]
    fn patch_replaces_sequences_and_adds_keys() {
        let out = patch(DOC, &ch(json!({"tags": ["x"], "due": "2026-12-10"})), None).unwrap();
        let fm = parse_yaml(split(&out).yaml.unwrap()).unwrap();
        assert_eq!(fm["tags"], json!(["x"]));
        assert_eq!(fm["due"], "2026-12-10");
        assert_eq!(fm["status"], "todo");
        assert!(!out.contains("  - a"));
    }

    #[test]
    fn patch_removes_keys() {
        let out = patch(DOC, &ch(json!({"custom_field": null})), None).unwrap();
        assert!(!out.contains("custom_field"));
        assert!(out.contains("title: Fix it"));
    }

    #[test]
    fn patch_zero_indent_sequence() {
        let doc = "---\ntags:\n- a\n- b\nstatus: x\n---\nbody\n";
        let out = patch(doc, &ch(json!({"tags": ["c"]})), None).unwrap();
        let fm = parse_yaml(split(&out).yaml.unwrap()).unwrap();
        assert_eq!(fm["tags"], json!(["c"]));
        assert_eq!(fm["status"], "x");
    }

    #[test]
    fn patch_crlf_and_body_replace() {
        let doc = "---\r\nid: a\r\n---\r\nold\r\n";
        let out = patch(doc, &ch(json!({"id": "a"})), Some("new\nline\n")).unwrap();
        assert_eq!(out, "---\r\nid: a\r\n---\r\nnew\r\nline\r\n");
    }

    #[test]
    fn no_frontmatter_file() {
        let out = patch("just text\n", &ch(json!({"id": "n"})), None).unwrap();
        assert!(out.starts_with("---\nid: n\n---\njust text"));
    }

    #[test]
    fn invalid_yaml_is_rejected_not_rewritten() {
        let doc = "---\nid: [unclosed\n---\nbody\n";
        assert!(patch(doc, &ch(json!({"id": "x"})), None).is_err());
    }

    #[test]
    fn unicode_and_quotes_roundtrip() {
        let out = patch(DOC, &ch(json!({"title": "Починить: экспорт \"кадров\""})), None).unwrap();
        let fm = parse_yaml(split(&out).yaml.unwrap()).unwrap();
        assert_eq!(fm["title"], "Починить: экспорт \"кадров\"");
    }

    #[test]
    fn compose_roundtrip() {
        let s = compose(&ch(json!({"id": "x", "title": "T", "tags": ["a"]})), "# Hi").unwrap();
        let sp = split(&s);
        let fm = parse_yaml(sp.yaml.unwrap()).unwrap();
        assert_eq!(fm["id"], "x");
        assert_eq!(sp.body.trim(), "# Hi");
    }
}
