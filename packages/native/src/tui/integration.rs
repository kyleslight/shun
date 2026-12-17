use super::*;
use std::process::Command;
pub(super) fn open_desktop(id: &str) -> Result<()> {
    ensure!(id.is_empty() || safe(id), "Invalid conversation");
    let directory = data();
    fs::create_dir_all(&directory)?;
    let file = directory.join("open-conversation");
    if !id.is_empty() {
        let temp = directory.join(uid());
        fs::write(&temp, id)?;
        fs::rename(temp, &file)?;
    }
    #[cfg(target_os = "macos")]
    let opened = Command::new("/usr/bin/open")
        .args(["-a", "Shun"])
        .status()
        .is_ok_and(|s| s.success());
    #[cfg(not(target_os = "macos"))]
    let opened = {
        let exe = fs::read_to_string(directory.join("desktop-path"))
            .context("Shun Desktop is not installed")?;
        Command::new(exe.trim())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
    };
    if !opened {
        let _ = fs::remove_file(file);
        bail!("Could not open Shun Desktop")
    }
    Ok(())
}
pub(super) fn git_status(ws: &str) -> String {
    if ws.is_empty() {
        return String::new();
    }
    let Ok(out) = Command::new("git")
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "--branch",
            "--untracked-files=normal",
        ])
        .current_dir(ws)
        .output()
    else {
        return String::new();
    };
    let s = String::from_utf8_lossy(&out.stdout);
    let mut lines = s.lines();
    let head = lines
        .next()
        .unwrap_or_default()
        .trim_start_matches("## ")
        .trim_start_matches("No commits yet on ")
        .trim_start_matches("Initial commit on ");
    let branch = head.split("...").next().unwrap_or_default();
    format!("{branch}{}", if lines.next().is_some() { "*" } else { "" })
}
pub(super) fn pasted_path(s: &str) -> Option<PathBuf> {
    let raw = s.trim().trim_matches(['\'', '"']);
    let path = if raw.starts_with("file://") {
        reqwest::Url::parse(raw).ok()?.to_file_path().ok()?
    } else {
        PathBuf::from(raw.replace("\\ ", " "))
    };
    if !path.is_absolute()
        || !matches!(
            path.extension()?.to_str()?.to_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp"
        )
    {
        return None;
    }
    path.is_file().then_some(path)
}
pub(super) fn install_skill(path: &Path) -> Result<()> {
    fn copy(dir: &Path, dest: &Path, remaining: &mut u64, depth: usize) -> Result<()> {
        ensure!(depth < 24, "Package too deeply nested");
        fs::create_dir(dest)?;
        for entry in fs::read_dir(dir)? {
            let e = entry?;
            let ty = e.file_type()?;
            let to = dest.join(e.file_name());
            if ty.is_dir() {
                copy(&e.path(), &to, remaining, depth + 1)?
            } else {
                ensure!(ty.is_file(), "Only regular files are supported");
                *remaining = remaining
                    .checked_sub(e.metadata()?.len())
                    .context("Package too large")?;
                fs::copy(e.path(), to)?;
            }
        }
        Ok(())
    }
    let path = path.canonicalize()?;
    let source = if path.ends_with("SKILL.md") {
        path.parent().context("Invalid path")?
    } else {
        &path
    };
    ensure!(
        source.join("SKILL.md").is_file(),
        "Choose a local folder containing SKILL.md"
    );
    let dir = root().join("skills");
    fs::create_dir_all(&dir)?;
    ensure!(
        !dir.canonicalize()?.starts_with(source),
        "Choose a single Skill folder"
    );
    let dest = dir.join(source.file_name().context("Invalid package name")?);
    ensure!(!dest.exists(), "Skill already installed");
    let temp = root().join(uid());
    let result = copy(source, &temp, &mut (64 * 1024 * 1024), 0).and_then(|_| {
        fs::rename(&temp, dest)?;
        Ok(())
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(temp);
    }
    result
}
