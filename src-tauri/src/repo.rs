//! Read-only sandbox over project repositories for agents.
//!
//! An agent may only reach a repository that the owner both linked to a project AND approved
//! for agent access in the app (approval is stored in the portable settings, outside the
//! workspace, so editing a Markdown file cannot grant access). Every path is resolved,
//! canonicalized and checked to stay inside the approved root (symlinks/junctions included).
//! Nothing in this module writes, executes or modifies anything.

use crate::fsutil;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MAX_READ_BYTES: u64 = 400 * 1024;
const MAX_LIST: usize = 2000;
const SKIP_DIRS: &[&str] = &[
    ".git", "node_modules", "target", ".godot", ".import", ".vs", ".idea", "Library", "Temp", "Obj", "obj", "Binaries",
    "Intermediate", "Saved", "DerivedDataCache", "build", "Build", "dist", "out", "__pycache__", ".venv", "venv", ".gradle",
];
/// Files that may hold secrets are never served, even inside an approved repository.
const SECRET_PATTERNS: &[&str] = &[".env", "id_rsa", "id_ed25519", ".pem", ".key", ".pfx", ".p12", "credentials", "secrets", ".npmrc", ".pypirc", ".netrc"];

#[derive(Debug, Clone)]
pub struct Root {
    pub project: String,
    pub path: PathBuf,
}

pub fn is_secret(name: &str) -> bool {
    let n = name.to_lowercase();
    SECRET_PATTERNS.iter().any(|p| if p.starts_with('.') { n == *p || n.ends_with(p) || n.starts_with(&format!("{p}.")) } else { n.contains(p) })
}

/// Resolve `rel` inside `root`, refusing anything that escapes it.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf> {
    let root_c = fsutil::canonical(root)?;
    let clean = fsutil::clean_relative(rel)?;
    for comp in clean.components() {
        let s = comp.as_os_str().to_string_lossy();
        if s.eq_ignore_ascii_case(".git") {
            bail!("the .git folder is not readable through this tool; use the git tools instead");
        }
    }
    let joined = root_c.join(&clean);
    let real = fsutil::canonical(&joined)?;
    if !real.starts_with(&root_c) {
        bail!("path leaves the repository (link or junction): {rel}");
    }
    Ok(real)
}

pub fn list(root: &Path, rel: &str, depth: usize) -> Result<Value> {
    let base = resolve(root, rel)?;
    if !base.is_dir() {
        bail!("not a folder: {rel}");
    }
    let root_c = fsutil::canonical(root)?;
    let mut entries = Vec::new();
    let mut truncated = false;
    let walker = ignore::WalkBuilder::new(&base)
        .hidden(false)
        .git_ignore(true)
        .follow_links(false)
        .max_depth(Some(depth.clamp(1, 8)))
        .filter_entry(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        .build();
    for e in walker.flatten() {
        if e.depth() == 0 {
            continue;
        }
        if entries.len() >= MAX_LIST {
            truncated = true;
            break;
        }
        let p = e.path();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let rel_p = fsutil::display(p.strip_prefix(&root_c).unwrap_or(p));
        let name = e.file_name().to_string_lossy().to_string();
        if !is_dir && is_secret(&name) {
            continue;
        }
        let size = if is_dir { Value::Null } else { json!(e.metadata().map(|m| m.len()).unwrap_or(0)) };
        entries.push(json!({"path": rel_p, "dir": is_dir, "size": size}));
    }
    Ok(json!({"entries": entries, "truncated": truncated}))
}

pub fn read(root: &Path, rel: &str, offset: usize, limit: usize) -> Result<Value> {
    let p = resolve(root, rel)?;
    if !p.is_file() {
        bail!("not a file: {rel}");
    }
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if is_secret(&name) {
        bail!("`{name}` looks like a secrets file and is not readable");
    }
    let meta = std::fs::metadata(&p)?;
    if meta.len() > 20 * 1024 * 1024 {
        bail!("file is too large to read ({} MB)", meta.len() / 1024 / 1024);
    }
    let bytes = std::fs::read(&p)?;
    if bytes.iter().take(8000).any(|b| *b == 0) {
        bail!("binary file; not readable as text");
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let start = offset.saturating_sub(1).min(lines.len());
    let limit = if limit == 0 { 2000 } else { limit.min(5000) };
    let mut out = String::new();
    let mut end = start;
    for (i, l) in lines.iter().enumerate().skip(start).take(limit) {
        if out.len() as u64 > MAX_READ_BYTES {
            break;
        }
        out.push_str(&format!("{:>5}\t{}\n", i + 1, l));
        end = i + 1;
    }
    Ok(json!({
        "path": rel, "total_lines": lines.len(), "from": start + 1, "to": end,
        "next_offset": if end < lines.len() { json!(end + 1) } else { Value::Null },
        "content": out,
    }))
}

pub fn search(root: &Path, pattern: &str, glob: Option<&str>, max: usize, literal: bool) -> Result<Value> {
    let re = if literal {
        regex::RegexBuilder::new(&regex::escape(pattern)).case_insensitive(true).build()?
    } else {
        regex::RegexBuilder::new(pattern).size_limit(1 << 20).build().map_err(|e| anyhow!("invalid regex: {e}"))?
    };
    let root_c = fsutil::canonical(root)?;
    let mut wb = ignore::WalkBuilder::new(&root_c);
    wb.hidden(false).git_ignore(true).follow_links(false).filter_entry(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()));
    if let Some(g) = glob.filter(|g| !g.is_empty()) {
        let mut ob = ignore::overrides::OverrideBuilder::new(&root_c);
        for part in g.split(',') {
            ob.add(part.trim())?;
        }
        wb.overrides(ob.build()?);
    }
    let max = max.clamp(1, 500);
    let mut hits = Vec::new();
    let mut files_scanned = 0;
    'outer: for e in wb.build().flatten() {
        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if is_secret(&name) || e.metadata().map(|m| m.len() > 2 * 1024 * 1024).unwrap_or(true) {
            continue;
        }
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        if bytes.iter().take(4000).any(|b| *b == 0) {
            continue;
        }
        files_scanned += 1;
        let text = String::from_utf8_lossy(&bytes);
        for (i, line) in text.lines().enumerate() {
            if re.is_match(line) {
                let rel = fsutil::display(e.path().strip_prefix(&root_c).unwrap_or(e.path()));
                let l: String = line.chars().take(240).collect();
                hits.push(json!({"path": rel, "line": i + 1, "text": l}));
                if hits.len() >= max {
                    break 'outer;
                }
            }
        }
        if files_scanned > 50_000 {
            break;
        }
    }
    let truncated = hits.len() >= max;
    Ok(json!({"matches": hits, "truncated": truncated, "files_scanned": files_scanned}))
}

/// Common TODO/FIXME/HACK markers across the repository (read-only).
pub fn todo_markers(root: &Path, max: usize) -> Result<Value> {
    // A marker in a code comment (`// TODO`, `# FIXME`, `<!-- HACK`) or written as `TODO:` / `TODO(name)`.
    search(root, r"((//|#|/\*|\*|--|;|<!--)\s*(TODO|FIXME|HACK|XXX|BUG)\b)|\b(TODO|FIXME|HACK|XXX)[:(]", None, max, false)
}

/// Documentation-like files in a repository: README, docs folders, agent context files.
pub fn doc_files(root: &Path) -> Result<Vec<String>> {
    let root_c = fsutil::canonical(root)?;
    let mut out = Vec::new();
    let walker = ignore::WalkBuilder::new(&root_c)
        .hidden(false)
        .git_ignore(true)
        .max_depth(Some(5))
        .filter_entry(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        .build();
    for e in walker.flatten() {
        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".md") || name.ends_with(".mdx") || name.ends_with(".txt") && (name.starts_with("readme") || name.starts_with("todo")) {
            out.push(fsutil::display(e.path().strip_prefix(&root_c).unwrap_or(e.path())));
        }
        if out.len() > 1000 {
            break;
        }
    }
    out.sort_by_key(|p| (p.matches('/').count(), p.to_lowercase()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_blocks_escapes_and_secrets() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let repo = d.path().join("repo");
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs/a.md"), "hello\nTODO: fix\n").unwrap();
        std::fs::write(repo.join(".env"), "SECRET=1").unwrap();
        std::fs::write(d.path().join("outside.txt"), "nope").unwrap();
        assert!(read(&repo, "docs/a.md", 1, 0).is_ok());
        assert!(read(&repo, "../outside.txt", 1, 0).is_err());
        assert!(read(&repo, ".env", 1, 0).is_err());
        assert!(resolve(&repo, ".git/config").is_err());
        let l = list(&repo, "", 3).unwrap();
        assert!(!l.to_string().contains(".env"));
        let s = todo_markers(&repo, 10).unwrap();
        assert_eq!(s["matches"].as_array().unwrap().len(), 1);
        assert_eq!(doc_files(&repo).unwrap(), vec!["docs/a.md"]);
    }
}
