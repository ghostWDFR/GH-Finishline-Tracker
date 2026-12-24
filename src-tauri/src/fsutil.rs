//! Small filesystem helpers: atomic writes, content hashes, safe file names, path checks.

use anyhow::{anyhow, Result};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Temp-file prefix used for atomic writes; the watcher ignores these files.
pub const TMP_PREFIX: &str = ".~fl-";

/// Write a file atomically: write a sibling temp file in the same directory, flush, rename over.
/// The temp file lives next to the target (same drive), never in the system temp folder.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| anyhow!("path has no parent: {}", path.display()))?;
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = dir.join(format!("{TMP_PREFIX}{nonce:x}-{name}"));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    // std::fs::rename replaces an existing target on Windows (MoveFileExW + REPLACE_EXISTING).
    let mut last_err = None;
    for _ in 0..5 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                // Another process (editor, antivirus, indexer) may briefly hold the file.
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(anyhow!("could not replace {}: {}", path.display(), last_err.map(|e| e.to_string()).unwrap_or_default()))
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(&h.finalize()[..12])
}

/// Make a human-readable file name that is valid on Windows, Linux and macOS.
pub fn safe_file_stem(title: &str) -> String {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
        "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let mut s: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s = s.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    if s.chars().count() > 80 {
        s = s.chars().take(80).collect::<String>().trim_end().to_string();
    }
    if s.is_empty() {
        s = "untitled".into();
    }
    if RESERVED.contains(&s.to_uppercase().as_str()) {
        s.push('_');
    }
    s
}

/// Lowercase ASCII slug for IDs: "Space Shooter" -> "space-shooter".
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        // Non-latin names: fall back to a short hash so IDs stay ASCII and stable.
        out = format!("x{}", &hash_bytes(s.as_bytes())[..6]);
    }
    out
}

/// Pick a path that does not exist yet: "name.md", "name (2).md", ...
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for n in 2.. {
        let p = dir.join(format!("{stem} ({n}).{ext}"));
        if !p.exists() {
            return p;
        }
    }
    unreachable!()
}

/// Lexically normalize a relative path and reject anything that escapes its root.
pub fn clean_relative(rel: &str) -> Result<PathBuf> {
    let rel = rel.replace('\\', "/");
    // A drive letter ("C:/…") is absolute on Windows. Other systems take it for a folder name,
    // but the same workspace is opened on Windows too: refuse it everywhere.
    if rel.as_bytes().get(1) == Some(&b':') && rel.as_bytes()[0].is_ascii_alphabetic() {
        return Err(anyhow!("absolute paths are not allowed here: {rel}"));
    }
    let p = Path::new(&rel);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return Err(anyhow!("path escapes its root: {rel}"));
                }
            }
            Component::RootDir | Component::Prefix(_) => return Err(anyhow!("absolute paths are not allowed here: {rel}")),
        }
    }
    Ok(out)
}

/// Canonicalize and strip the Windows `\\?\` prefix for display.
pub fn canonical(p: &Path) -> Result<PathBuf> {
    let c = std::fs::canonicalize(p).map_err(|e| anyhow!("{}: {e}", p.display()))?;
    Ok(strip_verbatim(&c))
}

pub fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

/// Forward-slash display form of a path.
pub fn display(p: &Path) -> String {
    strip_verbatim(p).to_string_lossy().replace('\\', "/")
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names() {
        assert_eq!(safe_file_stem("Fix: a/b?"), "Fix a b");
        assert_eq!(safe_file_stem("CON"), "CON_");
        assert_eq!(safe_file_stem("  ..  "), "untitled");
        assert_eq!(safe_file_stem("Экспорт кадров"), "Экспорт кадров");
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Space Shooter"), "space-shooter");
        assert_eq!(slug("MyGame!!"), "mygame");
        assert!(slug("Дендроз").starts_with('x'));
    }

    #[test]
    fn relative_paths() {
        assert_eq!(clean_relative("a/./b/../c").unwrap(), PathBuf::from("a/c"));
        assert!(clean_relative("../x").is_err());
        assert!(clean_relative("a/../../x").is_err());
        assert!(clean_relative("C:/Windows").is_err());
        assert!(clean_relative("/etc").is_err());
    }

    #[test]
    fn atomic_write_replaces() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let p = d.path().join("a.md");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
}
