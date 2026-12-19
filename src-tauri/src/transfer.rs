//! Export and import of a whole workspace as one archive (.zip), without opening its folder.
//!
//! Export packs every file of the workspace folder except `.git` and the program's own temporary
//! and lock files. Nothing of the program itself is in it: its settings, the MCP access token and
//! the list of repositories open to agents are kept next to the program, never in a workspace.
//!
//! Import is careful. The archive is not trusted: every path must stay inside the chosen folder
//! and it must hold a `workspace.md`. Before anything is written, `plan` looks at the folder:
//!
//! - empty or not there yet: the workspace is created there (`Create`);
//! - the same workspace (the same `workspace_id`): an update; what is added, changed and newer on
//!   disk than in the archive is listed, and a newer file is replaced only when asked (`Update`);
//! - another workspace: refused (`OtherWorkspace`);
//! - a folder with other files: nothing is touched; a new folder inside it is offered (`OtherFiles`).
//!
//! A new workspace is unpacked into a temporary folder next to the target and moved into place
//! in one step. An update first copies every file it replaces to `_Backups/Import <time>/`, and
//! puts everything back if it fails halfway.

use crate::fsutil;
use crate::workspace::Workspace;
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The folder of the copies an update makes first, in the workspace root. The scan skips it.
pub const BACKUPS: &str = "_Backups";

/// Files and folders of a workspace that are never exported or imported.
fn skipped(rel: &str) -> bool {
    rel.split('/').any(|part| part == ".git" || part.starts_with(fsutil::TMP_PREFIX)) || rel.starts_with(&format!("{BACKUPS}/"))
}

/// Packs the workspace into `dest` (written in full first, then moved into place). Returns how
/// many files went in.
pub fn export(ws: &Workspace, dest: &Path) -> Result<usize> {
    ws.ensure_id()?;
    let dir = dest.parent().ok_or_else(|| anyhow!("choose a file to export to"))?;
    if fsutil::strip_verbatim(dest).starts_with(fsutil::strip_verbatim(&ws.root)) {
        bail!("the archive cannot be saved inside the workspace it packs; choose another folder");
    }
    let tmp = dir.join(format!("{}export-{}.zip", fsutil::TMP_PREFIX, std::process::id()));
    let result = (|| -> Result<usize> {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tmp).with_context(|| format!("cannot write {}", tmp.display()))?);
        let mut n = 0;
        for e in walkdir::WalkDir::new(&ws.root).follow_links(false).into_iter().filter_map(|e| e.ok()) {
            if !e.file_type().is_file() {
                continue;
            }
            let rel = fsutil::display(e.path().strip_prefix(&ws.root).unwrap_or(e.path()));
            if skipped(&rel) {
                continue;
            }
            let mut options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            if let Some(t) = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(zip_time) {
                options = options.last_modified_time(t);
            }
            zip.start_file(rel, options)?;
            zip.write_all(&std::fs::read(e.path())?)?;
            n += 1;
        }
        zip.finish()?;
        Ok(n)
    })();
    match result {
        Ok(n) => {
            std::fs::rename(&tmp, dest).with_context(|| format!("cannot write {}", dest.display()))?;
            Ok(n)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn zip_time(t: std::time::SystemTime) -> Option<zip::DateTime> {
    use chrono::{Datelike, Timelike};
    let l: chrono::DateTime<chrono::Local> = t.into();
    zip::DateTime::from_date_and_time(l.year().try_into().ok()?, l.month() as u8, l.day() as u8, l.hour() as u8, l.minute() as u8, l.second() as u8).ok()
}

fn local_time(t: zip::DateTime) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDate::from_ymd_opt(t.year().into(), t.month().into(), t.day().into())?.and_hms_opt(t.hour().into(), t.minute().into(), t.second().into())
}

/// One file of the archive: its path inside the workspace, its bytes and when it was changed.
struct Entry {
    rel: String,
    bytes: Vec<u8>,
    time: Option<chrono::NaiveDateTime>,
}

/// Reads the archive and checks it: every path stays inside the folder, and there is a `workspace.md`.
fn read_archive(archive: &Path) -> Result<Vec<Entry>> {
    let file = std::fs::File::open(archive).with_context(|| format!("cannot open {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file).context("this file is not a workspace archive (.zip) that can be read")?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut e = zip.by_index(i)?;
        if e.is_dir() {
            continue;
        }
        let Some(safe) = e.enclosed_name() else {
            bail!("the archive is refused: `{}` would be written outside the chosen folder", e.name());
        };
        let rel = fsutil::display(&safe);
        if rel.is_empty() || rel.contains(':') || skipped(&rel) {
            if rel.contains(':') {
                bail!("the archive is refused: `{}` is not a path inside a folder", e.name());
            }
            continue;
        }
        let mut bytes = Vec::with_capacity(e.size() as usize);
        e.read_to_end(&mut bytes)?;
        out.push(Entry { rel, bytes, time: e.last_modified().and_then(local_time) });
    }
    if !out.iter().any(|e| e.rel == "workspace.md") {
        bail!("the archive is refused: it has no workspace.md, so it is not a GH Finishline Tracker workspace");
    }
    Ok(out)
}

/// The `workspace_id` and name in the text of a `workspace.md`.
fn identity(text: &str) -> (Option<String>, String) {
    let fm = crate::frontmatter::split(text).yaml.and_then(|y| crate::frontmatter::parse_yaml(y).ok()).unwrap_or_default();
    let get = |k: &str| fm.get(k).and_then(|v| v.as_str()).map(str::to_string);
    (get("workspace_id"), get("name").unwrap_or_else(|| "Workspace".into()))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "case", rename_all = "snake_case")]
pub enum Plan {
    /// The folder is empty or not there yet: the workspace is created there.
    Create { folder: String, name: String, files: usize },
    /// The same workspace: an update.
    Update { folder: String, name: String, added: Vec<String>, changed: Vec<String>, newer_on_disk: Vec<String>, unchanged: usize },
    /// Another workspace is there: nothing is written.
    OtherWorkspace { folder: String, name: String, archive_name: String },
    /// The folder holds other files: nothing is touched; `suggested` is a new folder inside it.
    OtherFiles { folder: String, suggested: String, name: String },
}

/// What importing `archive` into `folder` would do. Writes nothing.
pub fn plan(archive: &Path, folder: &Path) -> Result<Plan> {
    let entries = read_archive(archive)?;
    let ws_text = entries.iter().find(|e| e.rel == "workspace.md").map(|e| String::from_utf8_lossy(&e.bytes).to_string()).unwrap_or_default();
    let (id, name) = identity(&ws_text);
    let shown = fsutil::display(folder);
    if !folder.exists() || folder.read_dir().map(|mut d| d.next().is_none()).unwrap_or(false) {
        return Ok(Plan::Create { folder: shown, name, files: entries.len() });
    }
    if !folder.is_dir() {
        bail!("{shown} is a file, not a folder");
    }
    if let Ok(text) = std::fs::read_to_string(folder.join("workspace.md")) {
        let (there, there_name) = identity(&text);
        if id.is_none() || there != id {
            return Ok(Plan::OtherWorkspace { folder: shown, name: there_name, archive_name: name });
        }
        let (mut added, mut changed, mut newer) = (Vec::new(), Vec::new(), Vec::new());
        let mut unchanged = 0;
        for e in &entries {
            let path = folder.join(&e.rel);
            match std::fs::read(&path) {
                Err(_) => added.push(e.rel.clone()),
                Ok(disk) if disk == e.bytes => unchanged += 1,
                Ok(_) => {
                    let disk_time = std::fs::metadata(&path).and_then(|m| m.modified()).ok().map(|t| chrono::DateTime::<chrono::Local>::from(t).naive_local());
                    // The archive keeps times to two seconds.
                    let newer_here = matches!((disk_time, e.time), (Some(d), Some(a)) if d > a + chrono::Duration::seconds(2));
                    if newer_here { newer.push(e.rel.clone()) } else { changed.push(e.rel.clone()) }
                }
            }
        }
        return Ok(Plan::Update { folder: shown, name, added, changed, newer_on_disk: newer, unchanged });
    }
    let stem = fsutil::safe_file_stem(&name);
    let mut suggested = folder.join(&stem);
    let mut n = 2;
    while suggested.exists() {
        suggested = folder.join(format!("{stem} ({n})"));
        n += 1;
    }
    Ok(Plan::OtherFiles { folder: shown, suggested: fsutil::display(&suggested), name })
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Imported {
    pub folder: String,
    pub written: usize,
    /// Where the files an update replaced were copied first (empty for a new workspace).
    pub backup: Option<String>,
}

/// Imports as `plan` said. `replace_newer`: files newer on disk than in the archive are replaced
/// too (the owner was shown them and asked for it); otherwise they stay as they are.
pub fn apply(archive: &Path, folder: &Path, replace_newer: bool) -> Result<Imported> {
    let entries = read_archive(archive)?;
    match plan(archive, folder)? {
        Plan::Create { .. } => create(&entries, folder),
        Plan::Update { newer_on_disk, .. } => update(&entries, folder, if replace_newer { &[] } else { &newer_on_disk }),
        Plan::OtherWorkspace { name, .. } => bail!("{} holds another workspace ({name}); it is not written over. Choose another folder.", fsutil::display(folder)),
        Plan::OtherFiles { suggested, .. } => bail!("{} holds other files; they are not touched. Choose an empty folder, e.g. {suggested}.", fsutil::display(folder)),
    }
}

fn create(entries: &[Entry], folder: &Path) -> Result<Imported> {
    let parent = folder.parent().ok_or_else(|| anyhow!("choose a folder for the workspace"))?;
    std::fs::create_dir_all(parent)?;
    let staging = parent.join(format!("{}import-{}", fsutil::TMP_PREFIX, std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let result = (|| -> Result<()> {
        for e in entries {
            let path = staging.join(&e.rel);
            std::fs::create_dir_all(path.parent().unwrap_or(&staging))?;
            std::fs::write(&path, &e.bytes)?;
        }
        if folder.exists() {
            std::fs::remove_dir(folder).with_context(|| format!("{} is not empty any more", fsutil::display(folder)))?;
        }
        std::fs::rename(&staging, folder).with_context(|| format!("cannot create {}", fsutil::display(folder)))?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(Imported { folder: fsutil::display(folder), written: entries.len(), backup: None })
}

fn update(entries: &[Entry], folder: &Path, keep: &[String]) -> Result<Imported> {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
    let backup = folder.join(BACKUPS).join(format!("Import {stamp}"));
    // What was done so far: the file, and the copy of what was there before (None: it was new).
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let result = (|| -> Result<usize> {
        let mut written = 0;
        for e in entries {
            if keep.contains(&e.rel) {
                continue;
            }
            let path = folder.join(&e.rel);
            let before = std::fs::read(&path).ok();
            if before.as_deref() == Some(e.bytes.as_slice()) {
                continue;
            }
            let copy = match before {
                Some(old) => {
                    let c = backup.join(&e.rel);
                    std::fs::create_dir_all(c.parent().unwrap_or(&backup))?;
                    std::fs::write(&c, old)?;
                    Some(c)
                }
                None => None,
            };
            fsutil::atomic_write(&path, &e.bytes)?;
            done.push((path, copy));
            written += 1;
        }
        Ok(written)
    })();
    match result {
        Ok(written) => Ok(Imported { folder: fsutil::display(folder), written, backup: backup.exists().then(|| fsutil::display(&backup)) }),
        Err(e) => {
            // Put everything back as it was.
            for (path, copy) in done.into_iter().rev() {
                match copy {
                    Some(c) => {
                        if let Ok(old) = std::fs::read(&c) {
                            let _ = fsutil::atomic_write(&path, &old);
                        }
                    }
                    None => {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
            Err(e.context("the import stopped halfway; the workspace was put back as it was"))
        }
    }
}

/// Reads one file of an archive's entries by path; for tests.
#[cfg(test)]
fn names(archive: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    read_archive(archive).unwrap().into_iter().map(|e| (e.rel, e.bytes)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap()
    }

    fn workspace(root: &Path) -> Workspace {
        let ws = Workspace::open(root).unwrap();
        ws.initialize("Home").unwrap();
        ws.create("task", json!({"title": "Keep me"}).as_object().unwrap().clone(), "").unwrap();
        ws
    }

    #[test]
    fn export_then_import_into_each_kind_of_folder() {
        let (src, out) = (dir(), dir());
        let ws = workspace(src.path());
        std::fs::create_dir_all(src.path().join(".git")).unwrap();
        std::fs::write(src.path().join(".git/HEAD"), "ref").unwrap();
        let zip = out.path().join("home.zip");
        assert!(export(&ws, &src.path().join("inside.zip")).is_err(), "never inside the workspace");
        export(&ws, &zip).unwrap();
        let files = names(&zip);
        assert!(files.contains_key("workspace.md") && files.contains_key("Tasks/Global/Keep me.md"));
        assert!(!files.keys().any(|k| k.starts_with(".git/") || k.contains(fsutil::TMP_PREFIX)));
        assert!(files.contains_key(".gitignore"));
        assert!(String::from_utf8_lossy(&files["workspace.md"]).contains("workspace_id:"));

        // 1. A folder that is not there yet: created.
        let target = out.path().join("Copy");
        assert!(matches!(plan(&zip, &target).unwrap(), Plan::Create { .. }));
        apply(&zip, &target, false).unwrap();
        assert!(target.join("Tasks/Global/Keep me.md").is_file());
        assert!(!out.path().read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(fsutil::TMP_PREFIX)));

        // 2. The same workspace: an update; a file newer on disk is listed and kept unless asked.
        let copy = Workspace::open(&target).unwrap();
        let task = target.join("Tasks/Global/Keep me.md");
        std::thread::sleep(std::time::Duration::from_millis(2100));
        std::fs::write(&task, "---\nid: task-g-001\ntype: task\ntitle: Changed here\nstatus: todo\n---\n").unwrap();
        std::fs::write(target.join("Notes.md"), "mine").unwrap();
        match plan(&zip, &target).unwrap() {
            Plan::Update { newer_on_disk, added, .. } => {
                assert_eq!(newer_on_disk, vec!["Tasks/Global/Keep me.md"]);
                assert!(added.is_empty());
            }
            p => panic!("{p:?}"),
        }
        apply(&zip, &target, false).unwrap();
        assert!(std::fs::read_to_string(&task).unwrap().contains("Changed here"), "a newer file is never replaced silently");
        let done = apply(&zip, &target, true).unwrap();
        assert!(!std::fs::read_to_string(&task).unwrap().contains("Changed here"));
        let backup = PathBuf::from(done.backup.unwrap());
        assert!(std::fs::read_to_string(backup.join("Tasks/Global/Keep me.md")).unwrap().contains("Changed here"));
        assert_eq!(std::fs::read_to_string(target.join("Notes.md")).unwrap(), "mine", "files not in the archive stay");
        assert!(copy.scan().records.iter().all(|r| !r.path.starts_with(BACKUPS)), "backups are not records");

        // 3. Another workspace: refused.
        let other = dir();
        Workspace::open(other.path()).unwrap().initialize("Other").unwrap();
        assert!(matches!(plan(&zip, other.path()).unwrap(), Plan::OtherWorkspace { .. }));
        assert!(apply(&zip, other.path(), true).is_err());

        // 4. Other files: untouched, a folder inside is offered.
        let busy = dir();
        std::fs::write(busy.path().join("photo.jpg"), "x").unwrap();
        match plan(&zip, busy.path()).unwrap() {
            Plan::OtherFiles { suggested, .. } => assert!(suggested.ends_with("/Home")),
            p => panic!("{p:?}"),
        }
        assert!(apply(&zip, busy.path(), false).is_err());
        assert_eq!(busy.path().read_dir().unwrap().count(), 1);
    }

    #[test]
    fn unsafe_and_foreign_archives_are_refused() {
        let out = dir();
        let make = |name: &str, files: &[(&str, &str)]| {
            let p = out.path().join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            for (f, text) in files {
                z.start_file(*f, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(text.as_bytes()).unwrap();
            }
            z.finish().unwrap();
            p
        };
        let escape = make("escape.zip", &[("workspace.md", "---\nname: X\n---\n"), ("../evil.md", "x")]);
        assert!(plan(&escape, &out.path().join("t")).unwrap_err().to_string().contains("outside"));
        let foreign = make("foreign.zip", &[("readme.txt", "hi")]);
        assert!(plan(&foreign, &out.path().join("t")).unwrap_err().to_string().contains("workspace.md"));
        assert!(!out.path().join("evil.md").exists() && !out.path().join("t").exists());
    }

    #[test]
    fn a_failed_update_puts_everything_back() {
        let (src, out) = (dir(), dir());
        let ws = workspace(src.path());
        let zip = out.path().join("a.zip");
        export(&ws, &zip).unwrap();
        let mut entries = read_archive(&zip).unwrap();
        let task = src.path().join("Tasks/Global/Keep me.md");
        let before = std::fs::read(&task).unwrap();
        // The first file changes, then a file that cannot be written stops the update.
        for e in entries.iter_mut() {
            if e.rel == "Tasks/Global/Keep me.md" {
                e.bytes = b"changed".to_vec();
            }
        }
        entries.push(Entry { rel: "workspace.md/cannot".into(), bytes: b"x".to_vec(), time: None });
        assert!(update(&entries, src.path(), &[]).is_err());
        assert_eq!(std::fs::read(&task).unwrap(), before);
    }
}
