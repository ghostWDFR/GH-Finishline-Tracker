//! The language of the interface.
//!
//! English is the source: the English text in the code is the key of its translation, and the
//! dictionaries are `locales/*.json`. A test reads this folder and names every text that has no
//! translation. A text must be looked up while it is drawn (`tr`), never kept: the language can
//! change at any moment.
//!
//! What stays English: names of fields and files inside the workspace, and everything an agent
//! reads (MCP tools, the command line, the rules written into a workspace).

use serde::Deserialize;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Id, and the name of the language in that language: it must be found by someone who cannot read
/// the current one. The ids are those of `i18n::LANGUAGES`.
pub const LANGUAGES: [(&str, &str); 5] = [("en", "English"), ("ru", "Русский"), ("de", "Deutsch"), ("fr", "Français"), ("es", "Español")];

pub use crate::i18n::Lang;

#[derive(Deserialize)]
struct Dictionary {
    plurals: HashMap<String, Vec<String>>,
    texts: HashMap<String, String>,
}

fn dictionary(lang: Lang) -> Option<&'static Dictionary> {
    static ALL: OnceLock<[Dictionary; 4]> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        [include_str!("../../locales/ru.json"), include_str!("../../locales/de.json"), include_str!("../../locales/fr.json"), include_str!("../../locales/es.json")]
            .map(|text| serde_json::from_str(text).expect("a dictionary in locales/ is broken"))
    });
    match lang {
        Lang::En => None,
        Lang::Ru => Some(&all[0]),
        Lang::De => Some(&all[1]),
        Lang::Fr => Some(&all[2]),
        Lang::Es => Some(&all[3]),
    }
}

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::En) };
}

pub fn lang() -> Lang {
    LANG.with(Cell::get)
}

pub fn apply(id: &str) {
    LANG.with(|l| l.set(Lang::of(id)));
}

/// The text in the current language. One English word can need two translations: the part of the
/// key after `##` tells them apart and is never shown.
pub fn tr(key: &'static str) -> &'static str {
    dictionary(lang()).and_then(|d| d.texts.get(key)).map(String::as_str).unwrap_or_else(|| key.split("##").next().unwrap_or(key))
}

/// Like `tr`, with `{name}` replaced: `trf("Created {id}", &[("id", &rec.id)])`.
pub fn trf(key: &'static str, vars: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = String::new();
    for part in parts(key) {
        match part {
            Part::Text(t) => out.push_str(t),
            Part::Var(name) => match vars.iter().find(|(n, _)| *n == name) {
                Some((_, v)) => out.push_str(&v.to_string()),
                None => out.push_str(name),
            },
        }
    }
    out
}

pub enum Part {
    Text(&'static str),
    Var(&'static str),
}

/// The translated text cut at its `{placeholders}`, for a sentence with something drawn inside.
pub fn parts(key: &'static str) -> Vec<Part> {
    let mut rest = tr(key);
    let mut out = Vec::new();
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        if open > 0 {
            out.push(Part::Text(&rest[..open]));
        }
        out.push(Part::Var(&rest[open + 1..open + close]));
        rest = &rest[open + close + 1..];
    }
    if !rest.is_empty() {
        out.push(Part::Text(rest));
    }
    out
}

/// The form of a noun for a count, without the number: `noun(3, "task")` is "tasks".
pub fn noun(n: i64, one: &'static str) -> String {
    noun_of(n, one, None)
}

fn noun_of(n: i64, one: &'static str, many: Option<&'static str>) -> String {
    let n = n.abs();
    let Some(forms) = dictionary(lang()).and_then(|d| d.plurals.get(one)) else {
        return if n == 1 { one.to_string() } else { many.map(str::to_string).unwrap_or_else(|| format!("{one}s")) };
    };
    let i = match lang() {
        Lang::Ru => match (n % 10, n % 100) {
            (1, r) if r != 11 => 0,
            (2..=4, r) if !(12..=14).contains(&r) => 1,
            _ => 2,
        },
        Lang::Fr => usize::from(n > 1),
        _ => usize::from(n != 1),
    };
    forms.get(i).or(forms.last()).cloned().unwrap_or_default()
}

/// A count with its noun: `plural(3, "task")` is "3 tasks".
pub fn plural(n: usize, one: &'static str) -> String {
    format!("{n} {}", noun(n as i64, one))
}

/// Like `plural`, when the English plural is not the noun with an "s".
pub fn plural_of(n: usize, one: &'static str, many: &'static str) -> String {
    format!("{n} {}", noun_of(n as i64, one, Some(many)))
}

/// With a capital first letter: many languages write months, days and counts in small letters
/// even where a heading starts.
pub fn capital(text: &str) -> String {
    let mut ch = text.chars();
    ch.next().map(|f| f.to_uppercase().chain(ch).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_and_counts() {
        apply("ru");
        assert_eq!(tr("Cancel"), "Отмена");
        assert_eq!(plural(2, "task"), "2 задачи");
        assert_eq!(plural(11, "task"), "11 задач");
        apply("en");
        assert_eq!(plural(1, "task"), "1 task");
        assert_eq!(trf("Created {id}", &[("id", &"t-1")]), "Created t-1");
    }

    /// Every text of the interface is translated, and every translation keeps its placeholders.
    #[test]
    fn nothing_is_left_without_a_translation() {
        let call = regex::Regex::new(r#"\b(?:tr|trf|parts|rich|lazy)\(\s*(?:ui,\s*)?"((?:[^"\\]|\\.)*)""#).unwrap();
        let count = regex::Regex::new(r#"\b(?:plural|plural_of|noun)\([^"()]*(?:\([^()]*\)[^"()]*)*,\s*"((?:[^"\\]|\\.)*)""#).unwrap();
        let hole = regex::Regex::new(r"\{(\w+)\}").unwrap();
        let mut missing = Vec::new();
        for file in walkdir::WalkDir::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui")).into_iter().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "rs")) {
            if file.file_name() == "tr.rs" {
                continue;
            }
            let text = std::fs::read_to_string(file.path()).unwrap();
            for lang in [Lang::Ru, Lang::De, Lang::Fr, Lang::Es] {
                let d = dictionary(lang).unwrap();
                for m in call.captures_iter(&text) {
                    let key = m[1].replace("\\n", "\n").replace("\\\"", "\"");
                    match d.texts.get(&key) {
                        None => missing.push(format!("{lang:?} {}: {key}", file.file_name().to_string_lossy())),
                        Some(t) => {
                            let names = |s: &str| hole.captures_iter(s).map(|c| c[1].to_string()).collect::<std::collections::BTreeSet<_>>();
                            assert_eq!(names(&key), names(t), "placeholders of {key:?} in {lang:?}");
                        }
                    }
                }
                for m in count.captures_iter(&text) {
                    if !d.plurals.contains_key(&m[1]) {
                        missing.push(format!("{lang:?} plural: {}", &m[1]));
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "no translation for:\n{}", missing.join("\n"));
    }
}
