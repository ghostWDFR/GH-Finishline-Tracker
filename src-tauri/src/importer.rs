//! One-way import from an Obsidian "Projects Tracker" vault (project pages + reports).
//! The source vault is only read; nothing in it is changed.

use crate::frontmatter as fm;
use crate::fsutil;
use crate::workspace::Workspace;
use anyhow::{bail, Result};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

#[derive(serde::Serialize, Default)]
pub struct ImportResult {
    pub projects: Vec<String>,
    pub reports: Vec<String>,
    pub skipped: Vec<String>,
    pub repositories: Vec<String>,
}

fn find_dir(root: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|n| root.join(n)).find(|p| p.is_dir())
}

pub fn import_obsidian(ws: &Workspace, source: &Path) -> Result<ImportResult> {
    let projects_dir = find_dir(source, &["Tracking/Projects", "Projects"]);
    let reports_dir = find_dir(source, &["Tracking/Reports", "Reports"]);
    let Some(projects_dir) = projects_dir else {
        bail!("no `Projects` folder found in {} (expected Tracking/Projects or Projects)", source.display());
    };
    let mut res = ImportResult::default();
    let snap = ws.scan();
    let mut name_to_id: Vec<(String, String)> = Vec::new();

    for entry in std::fs::read_dir(&projects_dir)?.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if snap.records.iter().any(|r| r.kind == "project" && r.title().eq_ignore_ascii_case(&name)) {
            res.skipped.push(format!("{name} (already in workspace)"));
            continue;
        }
        let text = std::fs::read_to_string(&p)?;
        let sp = fm::split(&text);
        let src = sp.yaml.map(fm::parse_yaml).transpose()?.unwrap_or_default();
        let mut fields = Map::new();
        fields.insert("name".into(), json!(name));
        let mut repos = Vec::new();
        for (k, v) in src {
            match k.as_str() {
                "path" => {
                    if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
                        repos.push(s.to_string());
                    }
                }
                "type" => {
                    fields.insert("category".into(), v);
                }
                "tags" => {
                    let tags: Vec<Value> = v.as_array().cloned().unwrap_or_default().into_iter().filter(|t| t.as_str() != Some("project")).collect();
                    if !tags.is_empty() {
                        fields.insert("tags".into(), Value::Array(tags));
                    }
                }
                "status" if v.as_str() == Some("missing") => {
                    fields.insert("status".into(), json!("blocked"));
                    fields.insert("blockers".into(), json!("Repository path not found on disk (imported as `missing`)."));
                }
                _ if v.is_null() => {}
                _ => {
                    fields.insert(k, v);
                }
            }
        }
        if !repos.is_empty() {
            fields.insert("repositories".into(), json!(repos));
            res.repositories.extend(repos.iter().cloned());
        }
        let body = format!("# {name}\n\n{}", sp.body.trim_start_matches(['\r', '\n']).replace("\r\n", "\n"));
        let rec = ws.create("project", fields, &format!("\n{body}"))?;
        name_to_id.push((name.clone(), rec.id.clone()));
        res.projects.push(name);
    }

    if let Some(dir) = reports_dir {
        for entry in std::fs::read_dir(dir)?.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let text = std::fs::read_to_string(&p)?;
            let sp = fm::split(&text);
            let src = sp.yaml.map(fm::parse_yaml).transpose()?.unwrap_or_default();
            // "2026-12-05 Priority Review" -> date + title
            let (date, title) = match stem.split_once(' ') {
                Some((d, t)) if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok() => (d.to_string(), t.to_string()),
                _ => (src.get("date").and_then(Value::as_str).unwrap_or(&fsutil::today()).to_string(), stem.clone()),
            };
            let target = ws.root.join("Reports").join(format!("{}.md", fsutil::safe_file_stem(&stem)));
            if target.exists() {
                res.skipped.push(format!("report {stem} (already imported)"));
                continue;
            }
            let kind = match src.get("type").and_then(Value::as_str) {
                Some("priority-review") => "priority-review",
                _ => "review",
            };
            let mut fields = Map::new();
            fields.insert("id".into(), json!(format!("report-{}-{}", date.replace('-', ""), fsutil::slug(&title))));
            fields.insert("type".into(), json!("report"));
            fields.insert("title".into(), json!(title));
            fields.insert("kind".into(), json!(kind));
            fields.insert("created".into(), json!(date));
            fields.insert("author".into(), json!("imported"));
            let content = fm::compose(&fields, sp.body)?;
            fsutil::atomic_write(&target, content.as_bytes())?;
            res.reports.push(stem);
        }
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    /// Manual end-to-end check: FL_IMPORT_SRC=<vault> FL_IMPORT_DST=<new workspace> cargo test -- --ignored import_real
    #[test]
    #[ignore]
    fn import_real() {
        let src = std::env::var("FL_IMPORT_SRC").expect("FL_IMPORT_SRC");
        let dst = std::env::var("FL_IMPORT_DST").expect("FL_IMPORT_DST");
        std::fs::create_dir_all(&dst).unwrap();
        let ws = crate::workspace::Workspace::open(std::path::Path::new(&dst)).unwrap();
        ws.initialize("Demo").unwrap();
        let r = super::import_obsidian(&ws, std::path::Path::new(&src)).unwrap();
        println!("projects={:?} reports={:?} skipped={:?}", r.projects, r.reports, r.skipped);
        let snap = ws.scan();
        assert!(snap.issues.is_empty(), "{:?}", snap.issues);
        for rec in snap.records.iter().filter(|r| !r.issues.is_empty()) {
            println!("ISSUE {}: {:?}", rec.path, rec.issues);
        }
    }
}
