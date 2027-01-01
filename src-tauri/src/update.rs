//! Updates from GitHub releases.
//!
//! Nothing here runs on its own: the owner presses "Check for updates". The check reads the
//! latest published release, the download goes into a `download` folder next to the running
//! program, and the new version replaces the program file when the owner agrees to restart.
//!
//! A running program file cannot be overwritten on Windows, but it can be renamed: the old
//! file becomes `<name>.old`, the new one takes its place, and the leftovers are removed on the
//! next start.

use anyhow::{anyhow, bail, Context, Result};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// `owner/name` of the repository whose releases are the updates.
pub const REPO: &str = "ghostWDFR/GH-Finishline-Tracker";
/// Folder next to the program that receives the downloaded files.
pub const DOWNLOAD_DIR_NAME: &str = "download";
/// Every release archive starts with this.
const ASSET_PREFIX: &str = "GH-Finishline-Tracker-v";
/// Name of the program inside the Windows archive.
const WINDOWS_BINARY: &str = "GH Finishline Tracker.exe";
/// Name of the program inside the Linux archive.
const LINUX_BINARY: &str = "gh-finishline-tracker";
/// The program inside the macOS archive: a folder that macOS shows as one file.
const MAC_APP: &str = "GH Finishline Tracker.app";

const OFFLINE: &str = "No internet connection, or GitHub cannot be reached. Check the connection and try again.";

/// The file of a release that fits this system.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// SHA-256 of the file as GitHub reports it, lower case.
    pub sha256: Option<String>,
    /// A checksum list published with the release, used when GitHub reports no digest.
    pub checksums_url: Option<String>,
}

/// Result of a check.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Release {
    pub current: String,
    pub latest: String,
    /// The latest release is newer than the running program.
    pub available: bool,
    /// Page of the release, for systems without a ready build.
    pub page_url: String,
    pub asset: Option<Asset>,
}

static FOUND: Mutex<Option<Release>> = Mutex::new(None);
static READY: Mutex<Option<PathBuf>> = Mutex::new(None);
static RELAUNCH: Mutex<Option<PathBuf>> = Mutex::new(None);
static DOWNLOADING: AtomicBool = AtomicBool::new(false);

// ---------------------------------------------------------------- versions and releases

/// `v1.2.3` or `1.2.3` as numbers that compare in the right order.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.trim().trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

/// Archive name ending for this system, if releases are built for it.
fn platform_suffix() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x64.zip")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x64.tar.gz")
    } else if cfg!(target_os = "macos") {
        Some("macos-universal.tar.gz")
    } else {
        None
    }
}

fn download_prefix() -> String {
    format!("https://github.com/{REPO}/releases/download/")
}

/// A plain file name: no folders, nothing that could leave the download folder.
fn safe_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Reads the answer of the GitHub "latest release" request.
pub fn read_release(json: &Value, current: &str, suffix: Option<&str>) -> Result<Release> {
    let tag = json["tag_name"].as_str().unwrap_or_default();
    let latest = parse_version(tag).ok_or_else(|| anyhow!("The latest release has an unexpected version name: \"{tag}\"."))?;
    let running = parse_version(current).ok_or_else(|| anyhow!("This build has an unexpected version: \"{current}\"."))?;
    let releases = format!("https://github.com/{REPO}/releases");
    let page_url = json["html_url"].as_str().filter(|u| u.starts_with(&releases)).unwrap_or(&releases).to_string();

    let prefix = download_prefix();
    let files: Vec<(&str, &Value)> = json["assets"]
        .as_array()
        .map(|list| list.iter().filter_map(|a| Some((a["name"].as_str()?, a))).collect())
        .unwrap_or_default();
    let link = |a: &Value| a["browser_download_url"].as_str().filter(|u| u.starts_with(&prefix)).map(str::to_string);
    let asset = suffix.and_then(|suffix| {
        let (name, a) = files.iter().find(|(n, _)| n.starts_with(ASSET_PREFIX) && n.ends_with(suffix) && safe_name(n))?;
        let sums = format!("{name}.sha256");
        Some(Asset {
            name: name.to_string(),
            url: link(a)?,
            size: a["size"].as_u64().unwrap_or(0),
            sha256: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_ascii_lowercase),
            checksums_url: files.iter().find(|(n, _)| *n == "SHA256SUMS.txt" || *n == sums).and_then(|(_, a)| link(a)),
        })
    });
    Ok(Release {
        current: current.to_string(),
        latest: format!("{}.{}.{}", latest.0, latest.1, latest.2),
        available: latest > running,
        page_url,
        asset,
    })
}

/// Finds the checksum of `name` in a list with lines like `<sha256>  <file name>`.
pub fn checksum_for(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let hash = words.next()?;
        let file = words.next()?.trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())).then(|| hash.to_ascii_lowercase())
    })
}

// ---------------------------------------------------------------- network

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent(concat!("GH-Finishline-Tracker/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn network_error(e: ureq::Error) -> anyhow::Error {
    match e {
        ureq::Error::Status(404, _) => anyhow!("No release has been published yet."),
        ureq::Error::Status(403 | 429, _) => anyhow!("GitHub is limiting requests from this network. Try again in a few minutes."),
        ureq::Error::Status(code, _) => anyhow!("GitHub answered with error {code}. Try again later."),
        ureq::Error::Transport(_) => anyhow!(OFFLINE),
    }
}

fn get_text(url: &str) -> Result<String> {
    let response = agent().get(url).set("Accept", "application/vnd.github+json").call().map_err(network_error)?;
    response.into_string().map_err(|_| anyhow!(OFFLINE))
}

/// Asks GitHub for the latest published release and remembers the answer for the download.
pub fn check() -> Result<Release> {
    let body = get_text(&format!("https://api.github.com/repos/{REPO}/releases/latest"))?;
    let json: Value = serde_json::from_str(&body).context("GitHub sent an answer that cannot be read")?;
    let release = read_release(&json, env!("CARGO_PKG_VERSION"), platform_suffix())?;
    *FOUND.lock() = Some(release.clone());
    Ok(release)
}

/// Downloads the archive into `dir`, checks it and unpacks the program. Returns the program file.
pub fn download(asset: &Asset, dir: &Path, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("Cannot create the folder {}. Move the program to a folder you can write to", dir.display()))?;
    let archive = dir.join(&asset.name);
    let part = dir.join(format!("{}.part", asset.name));

    let response = agent().get(&asset.url).call().map_err(network_error)?;
    let total = response.header("Content-Length").and_then(|v| v.parse::<u64>().ok()).unwrap_or(asset.size);
    let mut reader = response.into_reader();
    let mut file = std::fs::File::create(&part).with_context(|| format!("Cannot write to {}", dir.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    let interrupted = || anyhow!("The download was interrupted. Check the connection and try again.");
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => {
                drop(file);
                let _ = std::fs::remove_file(&part);
                return Err(interrupted());
            }
        };
        file.write_all(&buffer[..n]).with_context(|| format!("Cannot write to {}", dir.display()))?;
        hasher.update(&buffer[..n]);
        done += n as u64;
        progress(done, total.max(done));
    }
    file.sync_all().ok();
    drop(file);
    if total > 0 && done != total {
        let _ = std::fs::remove_file(&part);
        return Err(interrupted());
    }

    let expected = match (&asset.sha256, &asset.checksums_url) {
        (Some(hash), _) => Some(hash.clone()),
        (None, Some(url)) => Some(
            checksum_for(&get_text(url)?, &asset.name).ok_or_else(|| anyhow!("The release does not list a checksum for {}.", asset.name))?,
        ),
        (None, None) => None,
    };
    if let Some(expected) = expected {
        if hex::encode(hasher.finalize()) != expected.to_ascii_lowercase() {
            let _ = std::fs::remove_file(&part);
            bail!("The downloaded file is damaged: its checksum does not match the release. Try again.");
        }
    }
    let _ = std::fs::remove_file(&archive);
    std::fs::rename(&part, &archive).with_context(|| format!("Cannot write to {}", dir.display()))?;
    extract(&archive, dir)
}

// ---------------------------------------------------------------- unpack and replace

/// Takes the program out of a release archive and writes it into `dir`.
pub fn extract(archive: &Path, dir: &Path) -> Result<PathBuf> {
    let name = archive.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let missing = || anyhow!("The release archive {name} does not contain the program.");
    let base = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
    let file = std::fs::File::open(archive).with_context(|| format!("Cannot open {}", archive.display()))?;

    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file).context("The downloaded archive cannot be read")?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).context("The downloaded archive cannot be read")?;
            if entry.is_file() && base(entry.name()) == WINDOWS_BINARY {
                let target = dir.join(WINDOWS_BINARY);
                std::io::copy(&mut entry, &mut std::fs::File::create(&target)?)?;
                return Ok(target);
            }
        }
        Err(missing())
    } else if name.ends_with("macos-universal.tar.gz") {
        let app = dir.join(MAC_APP);
        remove(&app);
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in tar.entries().context("The downloaded archive cannot be read")? {
            let mut entry = entry.context("The downloaded archive cannot be read")?;
            let path = entry.path()?.to_path_buf();
            // Only plain files inside the app, each at its own place there.
            let inside: PathBuf = path.components().skip_while(|c| c.as_os_str() != MAC_APP).collect();
            let plain = inside.components().all(|c| matches!(c, std::path::Component::Normal(_)));
            if inside.as_os_str().is_empty() || !plain || !entry.header().entry_type().is_file() {
                continue;
            }
            let target = dir.join(&inside);
            std::fs::create_dir_all(target.parent().unwrap_or(dir))?;
            entry.unpack(&target).with_context(|| format!("Cannot write to {}", dir.display()))?;
        }
        if app.join("Contents/MacOS").join(LINUX_BINARY).is_file() {
            Ok(app)
        } else {
            remove(&app);
            Err(missing())
        }
    } else if name.ends_with(".tar.gz") {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in tar.entries().context("The downloaded archive cannot be read")? {
            let mut entry = entry.context("The downloaded archive cannot be read")?;
            let path = entry.path()?.to_string_lossy().to_string();
            if entry.header().entry_type().is_file() && base(&path) == LINUX_BINARY {
                let target = dir.join(LINUX_BINARY);
                std::io::copy(&mut entry, &mut std::fs::File::create(&target)?)?;
                return Ok(target);
            }
        }
        Err(missing())
    } else {
        bail!("{name} is not an archive this program can unpack.")
    }
}

/// Removes a program: a file, or on macOS a folder.
fn remove(path: &Path) -> bool {
    if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }.is_ok()
}

fn old_path(program: &Path) -> PathBuf {
    let mut name = program.as_os_str().to_os_string();
    name.push(".old");
    PathBuf::from(name)
}

/// Puts `new` in the place of `program`. The previous file stays next to it as `<name>.old`
/// (it may still be running) and comes back if the new one cannot be moved in.
pub fn swap(program: &Path, new: &Path) -> Result<()> {
    let old = old_path(program);
    remove(&old);
    std::fs::rename(program, &old)
        .with_context(|| format!("Cannot replace {}. Check that the folder is not read-only", program.display()))?;
    if let Err(e) = std::fs::rename(new, program) {
        let _ = std::fs::rename(&old, program);
        return Err(anyhow!(e).context(format!("Cannot move the new version to {}", program.display())));
    }
    #[cfg(unix)]
    if program.is_file() {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// Removes the files this module left in a download folder, then the folder if it is empty.
/// Other files in a folder with the same name are not touched.
fn clean_download_dir(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(ASSET_PREFIX) || name == WINDOWS_BINARY || name == LINUX_BINARY || name == MAC_APP {
            remove(&entry.path());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

// ---------------------------------------------------------------- steps used by the app

fn download_dir() -> Result<PathBuf> {
    let exe = crate::settings::program().context("Cannot find the program file")?;
    Ok(exe.parent().map(Path::to_path_buf).unwrap_or_default().join(DOWNLOAD_DIR_NAME))
}

/// Downloads the release found by the last check. `progress` gets bytes done and bytes in total.
pub fn download_found(progress: impl FnMut(u64, u64)) -> Result<()> {
    let asset = FOUND
        .lock()
        .as_ref()
        .filter(|r| r.available)
        .and_then(|r| r.asset.clone())
        .ok_or_else(|| anyhow!("Check for updates first."))?;
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        bail!("The update is already downloading.");
    }
    let result = download_dir().and_then(|dir| download(&asset, &dir, progress));
    DOWNLOADING.store(false, Ordering::SeqCst);
    *READY.lock() = Some(result?);
    Ok(())
}

/// Replaces the program file with the downloaded version. The caller then closes the app, and
/// [`relaunch_if_updated`] starts the new version.
pub fn install() -> Result<()> {
    if cfg!(debug_assertions) {
        bail!("A development build does not replace itself. Install the update from a release build.");
    }
    let new = READY.lock().clone().filter(|p| p.exists()).ok_or_else(|| anyhow!("Download the update first."))?;
    // Taken before the swap: on Linux the path of a running program follows the renamed file.
    let program = crate::settings::program().context("Cannot find the program file")?;
    swap(&program, &new)?;
    *READY.lock() = None;
    *RELAUNCH.lock() = Some(program);
    Ok(())
}

/// Starts the new version after an installed update. Called once the app has finished closing.
pub fn relaunch_if_updated() {
    if let Some(program) = RELAUNCH.lock().take() {
        let _ = if program.is_dir() {
            std::process::Command::new("open").arg("-n").arg(program).spawn()
        } else {
            std::process::Command::new(program).spawn()
        };
    }
}

/// Called on start: removes the previous version left by an update and the downloaded files.
pub fn cleanup() {
    let Ok(exe) = crate::settings::program() else { return };
    let old = old_path(&exe);
    if old.exists() {
        // The previous version may still be closing; give it a few seconds.
        std::thread::spawn(move || {
            for _ in 0..20 {
                if remove(&old) || !old.exists() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
    }
    if let Some(dir) = exe.parent() {
        clean_download_dir(&dir.join(DOWNLOAD_DIR_NAME));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release_json(tag: &str) -> Value {
        let file = |name: &str| json!({"name": name, "size": 4_200_000, "browser_download_url": format!("{}{tag}/{name}", download_prefix())});
        json!({
            "tag_name": tag,
            "html_url": format!("https://github.com/{REPO}/releases/tag/{tag}"),
            "assets": [
                file("GH-Finishline-Tracker-v1.2.0-linux-x64.tar.gz"),
                file("GH-Finishline-Tracker-v1.2.0-windows-x64.zip"),
                file("SHA256SUMS.txt"),
            ],
        })
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert!(parse_version("1.10.0") > parse_version("1.9.9"));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1.2.3-beta"), None);
    }

    #[test]
    fn finds_the_build_for_this_system() {
        let r = read_release(&release_json("v1.2.0"), "1.0.0", Some("windows-x64.zip")).unwrap();
        assert!(r.available);
        assert_eq!(r.latest, "1.2.0");
        let asset = r.asset.unwrap();
        assert_eq!(asset.name, "GH-Finishline-Tracker-v1.2.0-windows-x64.zip");
        assert_eq!(asset.sha256, None);
        assert!(asset.checksums_url.unwrap().ends_with("/SHA256SUMS.txt"));
    }

    #[test]
    fn same_or_older_release_is_not_an_update() {
        assert!(!read_release(&release_json("v1.2.0"), "1.2.0", Some("windows-x64.zip")).unwrap().available);
        assert!(!read_release(&release_json("v1.2.0"), "2.0.0", Some("windows-x64.zip")).unwrap().available);
    }

    #[test]
    fn release_without_a_build_for_this_system_has_no_asset() {
        let r = read_release(&release_json("v1.2.0"), "1.0.0", None).unwrap();
        assert!(r.available && r.asset.is_none());
        let r = read_release(&release_json("v1.2.0"), "1.0.0", Some("macos-arm64.zip")).unwrap();
        assert!(r.asset.is_none());
    }

    #[test]
    fn refuses_files_from_another_address_and_reads_the_digest() {
        let mut json = release_json("v1.2.0");
        json["assets"][1]["browser_download_url"] = json!("https://example.com/GH-Finishline-Tracker-v1.2.0-windows-x64.zip");
        assert!(read_release(&json, "1.0.0", Some("windows-x64.zip")).unwrap().asset.is_none());

        let mut json = release_json("v1.2.0");
        json["assets"][1]["digest"] = json!("sha256:ABCDEF");
        let asset = read_release(&json, "1.0.0", Some("windows-x64.zip")).unwrap().asset.unwrap();
        assert_eq!(asset.sha256.as_deref(), Some("abcdef"));
    }

    #[test]
    fn unexpected_tag_is_an_error() {
        assert!(read_release(&json!({"tag_name": "nightly"}), "1.0.0", None).is_err());
    }

    #[test]
    fn reads_checksum_lists() {
        let hash = "A4010ED429D868A8EC8EC56AF5E821057AC08F543C40748C189AEE9F346D9CC7";
        let list = format!("{}  other.zip\n{hash}  app.zip\n", "0".repeat(64));
        assert_eq!(checksum_for(&list, "app.zip"), Some(hash.to_ascii_lowercase()));
        assert_eq!(checksum_for(&format!("{hash} *app.zip"), "app.zip"), Some(hash.to_ascii_lowercase()));
        assert_eq!(checksum_for(&list, "missing.zip"), None);
        assert_eq!(checksum_for("short  app.zip", "app.zip"), None);
    }

    #[test]
    fn unpacks_the_program_from_a_zip() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let archive = tmp.path().join("GH-Finishline-Tracker-v1.2.0-windows-x64.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("GH Finishline Tracker v1.2.0/README.txt", options).unwrap();
        zip.write_all(b"read me").unwrap();
        zip.start_file("GH Finishline Tracker v1.2.0/GH Finishline Tracker.exe", options).unwrap();
        zip.write_all(b"new program").unwrap();
        zip.finish().unwrap();

        let program = extract(&archive, tmp.path()).unwrap();
        assert_eq!(program, tmp.path().join(WINDOWS_BINARY));
        assert_eq!(std::fs::read(&program).unwrap(), b"new program");
    }

    #[test]
    fn unpacks_the_program_from_a_tar_gz() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let archive = tmp.path().join("GH-Finishline-Tracker-v1.2.0-linux-x64.tar.gz");
        let gz = flate2::write::GzEncoder::new(std::fs::File::create(&archive).unwrap(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        for (name, data) in [("README.txt", &b"read me"[..]), ("gh-finishline-tracker", &b"new program"[..])] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            tar.append_data(&mut header, format!("gh-finishline-tracker-v1.2.0/{name}"), data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();

        let program = extract(&archive, tmp.path()).unwrap();
        assert_eq!(program, tmp.path().join(LINUX_BINARY));
        assert_eq!(std::fs::read(&program).unwrap(), b"new program");
    }

    #[test]
    fn unpacks_and_swaps_the_app_folder_of_macos() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let archive = tmp.path().join("GH-Finishline-Tracker-v1.2.0-macos-universal.tar.gz");
        let gz = flate2::write::GzEncoder::new(std::fs::File::create(&archive).unwrap(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        let inside = ["Info.plist", "MacOS/gh-finishline-tracker", "Resources/icon.icns"].map(|f| format!("GH Finishline Tracker/{MAC_APP}/Contents/{f}"));
        for name in inside.iter().map(String::as_str).chain(["GH Finishline Tracker/README.txt"]) {
            let mut header = tar::Header::new_gnu();
            header.set_size(3);
            header.set_mode(if name.contains("MacOS") { 0o755 } else { 0o644 });
            header.set_cksum();
            tar.append_data(&mut header, name, &b"new"[..]).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();

        let download = tmp.path().join(DOWNLOAD_DIR_NAME);
        std::fs::create_dir_all(&download).unwrap();
        let app = extract(&archive, &download).unwrap();
        assert_eq!(app, download.join(MAC_APP));
        assert!(!download.join("README.txt").exists());

        let program = tmp.path().join(MAC_APP);
        std::fs::create_dir_all(program.join("Contents")).unwrap();
        std::fs::write(program.join("Contents/Info.plist"), "old").unwrap();
        swap(&program, &app).unwrap();
        let binary = program.join("Contents/MacOS/gh-finishline-tracker");
        assert_eq!(std::fs::read(&binary).unwrap(), b"new");
        assert_eq!(std::fs::read(old_path(&program).join("Contents/Info.plist")).unwrap(), b"old");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&binary).unwrap().permissions().mode() & 0o111, 0o111);
        }
        assert!(remove(&old_path(&program)) && !old_path(&program).exists());
    }

    #[test]
    fn archive_without_the_program_is_an_error() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let archive = tmp.path().join("empty.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        zip.start_file("README.txt", zip::write::SimpleFileOptions::default()).unwrap();
        zip.finish().unwrap();
        assert!(extract(&archive, tmp.path()).is_err());
        assert!(extract(&tmp.path().join("file.rar"), tmp.path()).is_err());
    }

    #[test]
    fn swap_replaces_the_program_and_keeps_the_old_one() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let program = tmp.path().join("app.exe");
        let new = tmp.path().join(DOWNLOAD_DIR_NAME).join("app.exe");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&program, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        std::fs::write(old_path(&program), "leftover").unwrap();

        swap(&program, &new).unwrap();

        assert_eq!(std::fs::read_to_string(&program).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(old_path(&program)).unwrap(), "old");
        assert!(!new.exists());
    }

    #[test]
    fn failed_swap_puts_the_program_back() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let program = tmp.path().join("app.exe");
        std::fs::write(&program, "old").unwrap();

        assert!(swap(&program, &tmp.path().join("missing.exe")).is_err());

        assert_eq!(std::fs::read_to_string(&program).unwrap(), "old");
        assert!(!old_path(&program).exists());
    }

    #[test]
    fn cleaning_removes_only_update_files() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let dir = tmp.path().join(DOWNLOAD_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("GH-Finishline-Tracker-v1.2.0-windows-x64.zip"), "x").unwrap();
        std::fs::write(dir.join("GH-Finishline-Tracker-v1.2.0-windows-x64.zip.part"), "x").unwrap();
        std::fs::write(dir.join(WINDOWS_BINARY), "x").unwrap();
        std::fs::write(dir.join("my-notes.txt"), "mine").unwrap();

        clean_download_dir(&dir);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert!(dir.join("my-notes.txt").is_file());

        std::fs::remove_file(dir.join("my-notes.txt")).unwrap();
        clean_download_dir(&dir);
        assert!(!dir.exists());
    }

    fn program_zip() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("GH Finishline Tracker v1.2.0/GH Finishline Tracker.exe", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&b"new program ".repeat(20_000)).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// Serves `body` to every request on a local port and returns the address.
    fn serve(body: Vec<u8>, requests: usize) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().take(requests) {
                let mut stream = stream.unwrap();
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    request.push(byte[0]);
                }
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body);
            }
        });
        address
    }

    fn asset(url: String, sha256: Option<String>) -> Asset {
        Asset { name: "GH-Finishline-Tracker-v1.2.0-windows-x64.zip".into(), url, size: 0, sha256, checksums_url: None }
    }

    #[test]
    fn download_reports_progress_checks_and_unpacks() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let dir = tmp.path().join(DOWNLOAD_DIR_NAME);
        let body = program_zip();
        let hash = hex::encode(Sha256::digest(&body)).to_ascii_uppercase();
        let size = body.len() as u64;
        let mut steps = Vec::new();

        let program = download(&asset(serve(body, 1), Some(hash)), &dir, |done, total| steps.push((done, total))).unwrap();

        assert_eq!(program, dir.join(WINDOWS_BINARY));
        assert_eq!(std::fs::read(&program).unwrap(), b"new program ".repeat(20_000));
        assert_eq!(steps.last(), Some(&(size, size)));
        assert!(steps.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn download_reads_the_checksum_list_of_the_release() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let body = program_zip();
        let mut asset = asset(serve(body.clone(), 1), None);
        let list = format!("{}  {}\n", hex::encode(Sha256::digest(&body)), asset.name);
        asset.checksums_url = Some(serve(list.into_bytes(), 1));

        assert!(download(&asset, tmp.path(), |_, _| {}).is_ok());
    }

    #[test]
    fn download_with_a_wrong_checksum_is_refused_and_removed() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let dir = tmp.path().join(DOWNLOAD_DIR_NAME);

        let error = download(&asset(serve(program_zip(), 1), Some("0".repeat(64))), &dir, |_, _| {}).unwrap_err();

        assert!(error.to_string().contains("checksum"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn download_without_a_connection_says_so() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        // A port that was just released: nothing listens there.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();

        let error = download(&asset(format!("http://127.0.0.1:{port}/file.zip"), None), tmp.path(), |_, _| {}).unwrap_err();

        assert_eq!(error.to_string(), OFFLINE);
    }

    /// Talks to GitHub: `cargo test live_check -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_check() {
        match check() {
            Ok(release) => println!("{release:?}"),
            Err(e) => println!("check failed: {e:#}"),
        }
    }
}
