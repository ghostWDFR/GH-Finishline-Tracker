//! Git CLI integration.
//!
//! Project repositories are strictly READ-ONLY: only the query functions in the first half of
//! this file may touch them, and they run with `GIT_OPTIONAL_LOCKS=0` so even `git status`
//! does not refresh the index. Write operations (init/commit/pull/push) exist only for the
//! workspace folder itself and are never exposed to agents.

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false", "-c", "color.ui=never"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| anyhow!("git is not available: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!(if err.is_empty() { format!("git {} failed", args.join(" ")) } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn is_repo(dir: &Path) -> bool {
    git(dir, &["rev-parse", "--is-inside-work-tree"]).map(|s| s.trim() == "true").unwrap_or(false)
}

// ------------------------------------------------------------------ read-only queries

pub fn status(dir: &Path) -> Result<Value> {
    if !dir.exists() {
        return Ok(json!({"exists": false, "is_repo": false}));
    }
    if !is_repo(dir) {
        let last = newest_mtime(dir);
        return Ok(json!({"exists": true, "is_repo": false, "last_activity": last}));
    }
    let branch = git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).map(|s| s.trim().to_string()).unwrap_or_default();
    let porcelain = git(dir, &["status", "--porcelain=v1", "-b", "--untracked-files=normal"]).unwrap_or_default();
    let mut changes = Vec::new();
    let mut ahead = 0;
    let mut behind = 0;
    let mut upstream = Value::Null;
    for line in porcelain.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            if let Some(i) = head.find("...") {
                let rest = &head[i + 3..];
                let up = rest.split_whitespace().next().unwrap_or("");
                upstream = json!(up);
            }
            if let Some(i) = head.find("[") {
                let info = &head[i + 1..head.len().saturating_sub(1)];
                for part in info.split(", ") {
                    if let Some(n) = part.strip_prefix("ahead ") {
                        ahead = n.parse().unwrap_or(0);
                    }
                    if let Some(n) = part.strip_prefix("behind ") {
                        behind = n.parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        if line.len() > 3 {
            changes.push(json!({"code": line[..2].to_string(), "path": line[3..].to_string()}));
        }
    }
    let last = git(dir, &["log", "-1", "--format=%H%x1f%cs%x1f%an%x1f%s"]).unwrap_or_default();
    let last_commit = parse_log_line(last.trim());
    let commits_30d: i64 =
        git(dir, &["rev-list", "--count", "--since=30.days", "HEAD"]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let commits_total: i64 = git(dir, &["rev-list", "--count", "HEAD"]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let first_commit_date = git(dir, &["log", "--reverse", "--max-parents=0", "--format=%cs"])
        .ok()
        .and_then(|s| s.lines().next().map(str::to_string));
    let remote = git(dir, &["remote", "get-url", "origin"]).map(|s| s.trim().to_string()).ok();
    let clean = changes.is_empty();
    let conflicted: Vec<&Value> = changes
        .iter()
        .filter(|c| matches!(c["code"].as_str(), Some("UU" | "AA" | "DD" | "AU" | "UA" | "DU" | "UD")))
        .collect();
    Ok(json!({
        "exists": true,
        "is_repo": true,
        "branch": branch,
        "upstream": upstream,
        "ahead": ahead,
        "behind": behind,
        "changes": changes,
        "conflicts": conflicted.len(),
        "working_tree_clean": clean,
        "note": "ahead/behind compare with the remote-tracking branch as of the last fetch",
        "last_commit": last_commit,
        "last_activity": last_commit.get("date"),
        "last_commit_date": last_commit.get("date"),
        "commits_30d": commits_30d,
        "commits_total": commits_total,
        "first_commit_date": first_commit_date,
        "remote": remote,
    }))
}

fn parse_log_line(line: &str) -> Value {
    let f: Vec<&str> = line.split('\u{1f}').collect();
    if f.len() < 4 {
        return Value::Null;
    }
    json!({"hash": f[0], "short": &f[0][..f[0].len().min(8)], "date": f[1], "author": f[2], "subject": f[3]})
}

pub fn recent_commits(dir: &Path, limit: usize, since: Option<&str>) -> Result<Vec<Value>> {
    if !is_repo(dir) {
        bail!("not a git repository: {}", dir.display());
    }
    let n = format!("-n{}", limit.clamp(1, 500));
    let mut args = vec!["log", n.as_str(), "--format=%H%x1f%cs%x1f%an%x1f%s"];
    let since_arg;
    if let Some(s) = since {
        since_arg = format!("--since={s}");
        args.push(&since_arg);
    }
    let out = git(dir, &args)?;
    Ok(out.lines().map(parse_log_line).filter(|v| !v.is_null()).collect())
}

/// One commit with its whole message (read-only).
pub struct Message {
    pub hash: String,
    pub date: String,
    pub subject: String,
    pub text: String,
}

/// The last `limit` commits with their whole messages (read-only).
pub fn commit_messages(dir: &Path, limit: usize) -> Result<Vec<Message>> {
    if !is_repo(dir) {
        bail!("not a git repository: {}", dir.display());
    }
    let n = format!("-n{}", limit.clamp(1, 1000));
    let out = git(dir, &["log", n.as_str(), "--format=%H%x1f%cs%x1f%s%x1f%B%x1e"])?;
    Ok(out
        .split('\u{1e}')
        .filter_map(|rec| {
            let f: Vec<&str> = rec.trim_start_matches(['\n', '\r']).splitn(4, '\u{1f}').collect();
            (f.len() == 4 && !f[0].is_empty()).then(|| Message { hash: f[0].to_string(), date: f[1].to_string(), subject: f[2].to_string(), text: f[3].to_string() })
        })
        .collect())
}

/// Ids a commit message says it closes: "closes <id>", "fixes <id>", "resolves <id>", "done <id>"
/// (any case, other forms of the verbs too, an optional `#` or `:`). Only the ids in `known` count,
/// so ordinary words after the verb are never taken for a task.
pub fn closed_ids<'a>(message: &str, known: &std::collections::HashSet<&'a str>) -> Vec<&'a str> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?i)\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?|done)\b\s*:?\s*#?([A-Za-z0-9][A-Za-z0-9._-]*)").unwrap());
    let mut out = Vec::new();
    for c in re.captures_iter(message) {
        let id = c[1].trim_end_matches(['.', '-', '_']);
        if let Some(k) = known.iter().find(|k| k.eq_ignore_ascii_case(id)) {
            if !out.contains(k) {
                out.push(*k);
            }
        }
    }
    out
}

/// Commits per day since `since` (YYYY-MM-DD), as `{"2026-12-01": 3, …}` (read-only).
pub fn commit_days(dir: &Path, since: &str) -> Result<Value> {
    if !is_repo(dir) {
        bail!("not a git repository: {}", dir.display());
    }
    if chrono::NaiveDate::parse_from_str(since, "%Y-%m-%d").is_err() {
        bail!("`since` must be a date in YYYY-MM-DD format");
    }
    let since_arg = format!("--since={since}T00:00:00");
    let out = git(dir, &["log", "--format=%cs", since_arg.as_str()])?;
    let mut days: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for line in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        *days.entry(line.to_string()).or_insert(0) += 1;
    }
    Ok(json!(days))
}

/// Files changed by one commit plus its message (read-only).
pub fn show_commit(dir: &Path, rev: &str) -> Result<String> {
    if !rev.chars().all(|c| c.is_ascii_hexdigit()) || rev.len() < 4 {
        bail!("`rev` must be a commit hash");
    }
    let out = git(dir, &["show", "--stat", "--format=%H%n%an <%ae>%n%cs%n%n%B", rev])?;
    Ok(truncate(out, 60_000))
}

/// Uncommitted diff, optionally for one path (read-only).
pub fn diff(dir: &Path, rel_path: Option<&str>, staged: bool) -> Result<String> {
    let mut args = vec!["diff", "--no-ext-diff", "--no-color"];
    if staged {
        args.push("--cached");
    }
    if let Some(p) = rel_path {
        args.push("--");
        args.push(p);
    }
    Ok(truncate(git(dir, &args)?, 80_000))
}

fn truncate(mut s: String, max: usize) -> String {
    if s.len() > max {
        let mut cut = max;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("\n… [truncated]");
    }
    s
}

/// Newest file modification date (YYYY-MM-DD), skipping build/cache folders. Used for non-git folders.
pub fn newest_mtime(dir: &Path) -> Option<String> {
    let mut newest: Option<std::time::SystemTime> = None;
    let walker = ignore::WalkBuilder::new(dir).hidden(true).git_ignore(true).max_depth(Some(6)).build();
    for e in walker.flatten().take(20_000) {
        if e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            if let Some(m) = e.metadata().ok().and_then(|m| m.modified().ok()) {
                if newest.map(|n| m > n).unwrap_or(true) {
                    newest = Some(m);
                }
            }
        }
    }
    newest.map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d").to_string())
}

/// Run git with a time limit (network commands must not hang the UI). Read-only callers only.
fn git_timeout(dir: &Path, args: &[&str], secs: u64) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=8")
        .env("LC_ALL", "C")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn().map_err(|e| anyhow!("git is not available: {e}"))?;
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let out = child.wait_with_output()?;
            if !status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                bail!(if err.is_empty() { "git failed".to_string() } else { err });
            }
            return Ok(String::from_utf8_lossy(&out.stdout).to_string());
        }
        if start.elapsed().as_secs() >= secs {
            let _ = child.kill();
            bail!("the remote did not answer within {secs} s");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Compare the local branch with the remote's *current* state without fetching.
/// `git ls-remote` only reads from the server; nothing in the repository is written.
pub fn remote_check(dir: &Path) -> Result<Value> {
    if !is_repo(dir) {
        bail!("not a git repository");
    }
    let branch = git(dir, &["rev-parse", "--abbrev-ref", "HEAD"])?.trim().to_string();
    let upstream = git(dir, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]).map(|s| s.trim().to_string()).ok();
    let (remote, remote_branch) = match &upstream {
        Some(u) => match u.split_once('/') {
            Some((r, b)) => (r.to_string(), b.to_string()),
            None => (u.clone(), branch.clone()),
        },
        None => {
            let remotes = git(dir, &["remote"])?;
            let r = remotes.lines().next().map(str::to_string).ok_or_else(|| anyhow!("no remote configured"))?;
            (r, branch.clone())
        }
    };
    let local = git(dir, &["rev-parse", "HEAD"])?.trim().to_string();
    let refname = format!("refs/heads/{remote_branch}");
    let out = git_timeout(dir, &["ls-remote", &remote, &refname], 12)?;
    let remote_head = out.split_whitespace().next().map(str::to_string);
    let Some(remote_head) = remote_head else {
        return Ok(json!({"state": "no_remote_branch", "remote": remote, "branch": remote_branch, "local_head": local}));
    };
    let known = git(dir, &["cat-file", "-e", &format!("{remote_head}^{{commit}}")]).is_ok();
    let count = |range: &str| -> Option<i64> { git(dir, &["rev-list", "--count", range]).ok().and_then(|s| s.trim().parse().ok()) };
    let (ahead, behind) = if known { (count(&format!("{remote_head}..HEAD")), count(&format!("HEAD..{remote_head}"))) } else { (None, None) };
    let state = if remote_head == local {
        "in_sync"
    } else if !known {
        // The remote has commits this clone has never seen.
        "remote_has_new_commits"
    } else {
        match (ahead.unwrap_or(0), behind.unwrap_or(0)) {
            (0, 0) => "in_sync",
            (_, 0) => "ahead",
            (0, _) => "behind",
            _ => "diverged",
        }
    };
    Ok(json!({
        "state": state, "remote": remote, "branch": remote_branch,
        "local_head": local, "remote_head": remote_head,
        "ahead": ahead, "behind": behind, "checked_at": crate::fsutil::now_iso(),
    }))
}

// ------------------------------------------------------------------ workspace sync (writes)

pub fn ws_init(dir: &Path) -> Result<String> {
    if is_repo(dir) {
        return Ok("already a git repository".into());
    }
    git(dir, &["init", "-b", "main"])
}

pub fn ws_commit_all(dir: &Path, message: &str) -> Result<String> {
    if message.trim().is_empty() {
        bail!("commit message is empty");
    }
    git(dir, &["add", "-A"])?;
    let staged = git(dir, &["diff", "--cached", "--name-only"])?;
    if staged.trim().is_empty() {
        return Ok("nothing to commit".into());
    }
    git(dir, &["commit", "-m", message])
}

pub fn ws_pull(dir: &Path) -> Result<String> {
    // A merge never overwrites local edits silently: conflicts stay in the files for the owner.
    git(dir, &["pull", "--no-rebase", "--no-edit"])
}

pub fn ws_push(dir: &Path) -> Result<String> {
    git(dir, &["push"])
}

pub fn ws_set_remote(dir: &Path, url: &str) -> Result<String> {
    if url.trim().is_empty() || url.starts_with('-') {
        bail!("invalid remote url");
    }
    if git(dir, &["remote", "get-url", "origin"]).is_ok() {
        git(dir, &["remote", "set-url", "origin", url])
    } else {
        git(dir, &["remote", "add", "origin", url])
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn commit_messages_name_the_tasks_they_close() {
        let known: std::collections::HashSet<&str> = ["task-g-001", "task-app-012"].into_iter().collect();
        assert_eq!(super::closed_ids("Fix export. Closes task-g-001", &known), vec!["task-g-001"]);
        assert_eq!(super::closed_ids("fixes #TASK-APP-012, resolved: task-g-001.", &known), vec!["task-app-012", "task-g-001"]);
        assert!(super::closed_ids("Close the menu; fix layout", &known).is_empty());
        assert!(super::closed_ids("mentions task-g-001 without a verb", &known).is_empty());
    }

    /// Manual: FL_REPOS="D:/a;D:/b" cargo test -- --ignored remote_check_real --nocapture
    #[test]
    #[ignore]
    fn remote_check_real() {
        for p in std::env::var("FL_REPOS").unwrap().split(';') {
            let st = super::status(std::path::Path::new(p)).unwrap();
            println!("{p}\n  status: clean={} ahead={} behind={} changes={}", st["working_tree_clean"], st["ahead"], st["behind"], st["changes"].as_array().map(|a| a.len()).unwrap_or(0));
            println!("  remote: {:?}", super::remote_check(std::path::Path::new(p)).map(|v| v.to_string()));
        }
    }
}
