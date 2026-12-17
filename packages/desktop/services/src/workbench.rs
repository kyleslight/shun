use super::*;
use std::io::{Read, Seek, SeekFrom};

/// Read a complete image after the first workspace page identified its format.
pub fn image_bytes(dir: &Path, path: &str) -> Result<Vec<u8>> {
    workspace::can_use("browse", "workspace.read")?;
    let file = fs::File::open(workspace::inside(&dir.canonicalize()?, path)?)?;
    const MAX: u64 = 64 << 20;
    ensure!(
        file.metadata()?.is_file() && file.metadata()?.len() <= MAX,
        "Image too large"
    );
    let mut bytes = Vec::new();
    file.take(MAX + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX, "Image too large");
    Ok(bytes)
}

fn files(root: &Path, method: &str, p: &V) -> Result<V> {
    let search = method == "workspace.search";
    let path = text(p, "path");
    let start = workspace::inside(root, path)?;
    if method == "workspace.read" {
        let mut f = fs::File::open(&start)?;
        let meta = f.metadata()?;
        ensure!(meta.is_file(), "Expected file");
        let offset = p["offset"].as_u64().unwrap_or(0).min(meta.len());
        f.seek(SeekFrom::Start(offset))?;
        let mut data = vec![];
        f.take(p["length"].as_u64().unwrap_or(1048576).clamp(1, 1048576))
            .read_to_end(&mut data)?;
        let mut v = json!({"path":path,"offset":offset,"size":meta.len(),"bytesRead":data.len(),"encoding":"base64","data":STANDARD.encode(&data)});
        let next = offset + data.len() as u64;
        if next < meta.len() {
            v["nextOffset"] = json!(next)
        }
        return Ok(v);
    }
    ensure!(search || method == "workspace.list", "Unknown file request");
    let query = text(p, "query").to_lowercase();
    let limit = p["limit"]
        .as_u64()
        .unwrap_or(500)
        .clamp(1, if search { 500 } else { 2000 }) as usize;
    let mut dirs = vec![(start, 0)];
    let mut entries = vec![];
    let mut seen = 0;
    while let Some((dir, depth)) = dirs.pop() {
        for e in fs::read_dir(&dir)?.flatten() {
            seen += 1;
            if entries.len() >= limit || seen > 100000 {
                return Ok(json!({"entries":entries,"truncated":true}));
            }
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() && !meta.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if meta.is_dir()
                && depth < 20
                && (search || p["recursive"] == true)
                && !matches!(name.as_str(), ".git" | "node_modules")
            {
                dirs.push((e.path(), depth + 1))
            }
            let rel = e
                .path()
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            if search && !rel.to_lowercase().contains(&query) {
                continue;
            }
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| jiff::Timestamp::try_from(t).ok())
                .map(|t| t.to_string());
            entries.push(json!({"path":rel,"name":name,"size":meta.len(),"modifiedAt":modified,"kind":if meta.is_dir(){"directory"}else{"file"}}))
        }
    }
    entries.sort_by_cached_key(|e| (e["kind"] != "directory", text(e, "path").to_lowercase()));
    Ok(json!({"entries":entries,"truncated":false}))
}
fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let result = std::process::Command::new("git")
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["--literal-pathspecs", "--no-optional-locks"])
        .args(args)
        .output()?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    Ok(result.stdout)
}
fn run(root: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&git(root, args)?).into_owned())
}
fn oid(s: &str) -> Result<&str> {
    ensure!(
        (40..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid commit"
    );
    Ok(s)
}
fn reference(s: &str) -> Result<&str> {
    ensure!(
        s == "HEAD"
            || s.starts_with("refs/heads/")
            || s.starts_with("refs/tags/")
            || s.starts_with("refs/remotes/")
            || oid(s).is_ok(),
        "Invalid reference"
    );
    Ok(s)
}
fn relative(path: &str) -> Result<&str> {
    ensure!(
        !path.is_empty()
            && Path::new(path)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
        "Invalid path"
    );
    Ok(path)
}
fn execute(root: &Path, p: &V) -> Result<V> {
    let action = text(p, "action");
    let name = text(p, "name");
    let r = text(p, "ref");
    let msg = text(p, "message");
    if matches!(action, "create-branch" | "tag") {
        ensure!(!name.is_empty() && !name.starts_with('-'), "Invalid name");
        run(root, &["check-ref-format", &format!("refs/heads/{name}")])?;
    }
    let output = match action {
        "init" => run(root, &["init"])?,
        "fetch" => run(root, &["fetch", "--all", "--prune"])?,
        "push" => run(root, &["push"])?,
        "pull" => run(root, &["pull", "--ff-only"])?,
        "commit" => run(root, &["commit", "-m", msg])?,
        "stash" => run(root, &["stash", "push", "--include-untracked", "-m", msg])?,
        "checkout" => {
            let branch = r
                .strip_prefix("refs/heads/")
                .context("Choose a local branch")?;
            run(root, &["switch", "--", branch])?
        }
        "create-branch" => run(
            root,
            &[
                "switch",
                "-c",
                name,
                if r.is_empty() { "HEAD" } else { reference(r)? },
            ],
        )?,
        "tag" => run(root, &["tag", name, reference(r)?])?,
        "merge" => run(root, &["merge", "--no-edit", reference(r)?])?,
        "cherry-pick" => run(root, &["cherry-pick", oid(r)?])?,
        "revert" => run(root, &["revert", "--no-edit", oid(r)?])?,
        "reset" => {
            let mode = text(p, "mode");
            ensure!(matches!(mode, "hard" | "soft" | "mixed"), "Invalid reset");
            run(root, &["reset", &format!("--{mode}"), oid(r)?])?
        }
        "stage" | "unstage" | "reset-file" => {
            let paths = rows(&p["paths"])
                .map(|v| relative(v.as_str().unwrap_or("")))
                .collect::<Result<Vec<_>>>()?;
            ensure!(!paths.is_empty(), "Select files");
            let changed = status(root)?;
            for path in paths {
                let f = rows(&changed["files"])
                    .find(|v| v["path"] == path)
                    .context("File no longer changed")?;
                match action {
                    "stage" => run(root, &["add", "--", path])?,
                    "unstage" => run(root, &["restore", "--staged", "--", path])?,
                    _ if f["untracked"] == true || f["index"] == "A" => {
                        if f["index"] == "A" {
                            run(root, &["restore", "--staged", "--", path])?;
                        }
                        run(root, &["clean", "-f", "--", path])?
                    }
                    _ => run(
                        root,
                        &[
                            "restore",
                            "--source=HEAD",
                            "--staged",
                            "--worktree",
                            "--",
                            path,
                        ],
                    )?,
                };
            }
            String::new()
        }
        _ => bail!("Unsupported action"),
    };
    Ok(json!({"action":action,"message":output.trim()}))
}
fn status(root: &Path) -> Result<V> {
    let raw = run(
        root,
        &[
            "status",
            "--porcelain=v1",
            "--branch",
            "--untracked-files=all",
            "-z",
        ],
    )?;
    let mut records = raw.split('\0');
    let head = records
        .next()
        .unwrap_or("")
        .trim_start_matches("## ")
        .trim_start_matches("No commits yet on ");
    let (branch, upstream) = head.split_once("...").unwrap_or((head, ""));
    let count = |key: &str| {
        head.split_once(key)
            .and_then(|(_, v)| {
                v.split(|c: char| !c.is_ascii_digit())
                    .next()?
                    .parse::<usize>()
                    .ok()
            })
            .unwrap_or(0)
    };
    let mut files = vec![];
    while let Some(s) = records.next() {
        let Some(path) = s.get(3..) else { continue };
        let (x, y) = (&s[..1], &s[1..2]);
        if s[..2].contains(['R', 'C']) {
            records.next();
        }
        files.push(json!({"path":path,"index":x,"worktree":y,"untracked":x=="?","staged":x!=" "&&x!="?","unstaged":y!=" "&&y!="?","conflicted":s[..2].contains('U')||matches!(&s[..2],"AA"|"DD")}));
    }
    let id = run(root, &["rev-parse", "--verify", "HEAD"]).unwrap_or_default();
    Ok(
        json!({"root":root,"head":branch,"oid":id.trim(),"upstream":upstream.split(' ').next(),"ahead":count("ahead "),"behind":count("behind "),"files":files,"detached":branch=="HEAD (no branch)"}),
    )
}
fn overview(root: &Path, p: &V) -> Result<V> {
    let repository = status(root)?;
    let mut refs = vec![];
    for line in run(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(refname:short)%00%(objectname)%00%(upstream:short)%00%(HEAD)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )?
    .lines()
    {
        let f: Vec<_> = line.split('\0').collect();
        if f.len() != 5 {
            continue;
        }
        refs.push(json!({"fullName":f[0],"name":f[1],"oid":f[2],"upstream":f[3],"current":f[4]=="*","kind":if f[0].starts_with("refs/heads/"){"branch"}else if f[0].starts_with("refs/tags/"){"tag"}else{"remote-branch"}}));
    }
    let mut remotes = std::collections::BTreeMap::new();
    for line in run(root, &["remote", "-v"])?.lines() {
        let mut f = line.split_whitespace();
        if let (Some(name), Some(url), Some(kind)) = (f.next(), f.next(), f.next()) {
            let item = remotes
                .entry(name.to_string())
                .or_insert(json!({"name":name}));
            item[if kind == "(fetch)" {
                "fetchUrl"
            } else {
                "pushUrl"
            }] = json!(url);
        }
    }
    let limit = p["limit"].as_u64().unwrap_or(160).clamp(25, 500) as usize;
    let skip = p["skip"].as_u64().unwrap_or(0).min(10000);
    let mut commits = vec![];
    if repository["oid"] != "" {
        let r = p["ref"].as_str().unwrap_or("HEAD");
        let log = run(
            root,
            &[
                "log",
                "--no-show-signature",
                "--no-color",
                "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%s%x1f%D%x1e",
                &format!("--max-count={}", limit + 1),
                &format!("--skip={skip}"),
                reference(r)?,
                "--",
            ],
        )?;
        for record in log.split('\x1e') {
            let f: Vec<_> = record.trim().split('\x1f').collect();
            if f.len() != 7 {
                continue;
            }
            commits.push(json!({"oid":f[0],"parents":f[1].split_whitespace().collect::<Vec<_>>(),"authorName":f[2],"authorEmail":f[3],"authoredAt":f[4],"subject":f[5],"refs":f[6].split(", ").filter(|s|!s.is_empty()).collect::<Vec<_>>()}));
        }
    }
    let more = commits.len() > limit;
    commits.truncate(limit);
    Ok(
        json!({"repository":repository,"refs":refs,"remotes":remotes.into_values().collect::<Vec<_>>(),"commits":commits,"hasMore":more}),
    )
}
pub fn request(dir: &Path, id: &str, view: &str, method: &str, p: &V) -> Result<V> {
    workspace::can_use(view, method)?;
    let root = dir.canonicalize()?;
    let path = text(p, "path");
    if view == "browse" {
        return files(&root, method, p);
    }
    ensure!(view == "review", "Unknown view");
    if method.starts_with("workspace.review.") {
        let diff = method == "workspace.review.diff";
        let info = workspace::baseline(
            &root,
            &json!({"id":id}),
            if diff { "patch" } else { "review" },
            path,
            json!({}),
        )?;
        return Ok(if diff {
            info
        } else {
            json!({"files":info["changes"],"root":root})
        });
    }
    let Ok(repo) = run(&root, &["rev-parse", "--show-toplevel"]) else {
        if method == "git.execute" && p["action"] == "init" {
            return execute(&root, p);
        }
        return Ok(json!({"unavailable":"not-repository"}));
    };
    let root = Path::new(repo.trim_end());
    let rev = text(p, "revision");
    match method {
        "git.overview" => overview(root, p),
        "git.execute" => execute(root, p),
        "git.commitFiles" => {
            let raw = run(
                root,
                &[
                    "diff-tree",
                    "--root",
                    "--no-commit-id",
                    "--name-status",
                    "-r",
                    "-z",
                    "--find-renames",
                    oid(rev)?,
                ],
            )?;
            let mut parts = raw.split('\0');
            let mut list = vec![];
            while let (Some(code), Some(file)) = (parts.next(), parts.next()) {
                let name = if code.starts_with(['R', 'C']) {
                    parts.next().unwrap_or(file)
                } else {
                    file
                };
                list.push(json!({"status":code,"path":name}));
            }
            Ok(json!({"files":list}))
        }
        "git.diff" => {
            relative(path)?;
            let mut diff = if p["working"] == true {
                let mut diff = run(
                    root,
                    &[
                        "diff",
                        "--cached",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--",
                        path,
                    ],
                )?;
                diff += &run(
                    root,
                    &["diff", "--no-ext-diff", "--no-textconv", "--", path],
                )?;
                if diff.is_empty()
                    && rows(&status(root)?["files"])
                        .any(|v| v["path"] == path && v["untracked"] == true)
                {
                    let file = workspace::inside(root, path)?;
                    ensure!(file.metadata()?.len() < 1500000, "File too large");
                    diff = similar::TextDiff::from_lines("", &fs::read_to_string(file)?)
                        .unified_diff()
                        .header("/dev/null", path)
                        .to_string();
                }
                diff
            } else {
                run(
                    root,
                    &[
                        "show",
                        "--no-color",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--format=",
                        oid(rev)?,
                        "--",
                        path,
                    ],
                )?
            };
            if diff.len() > 1500000 {
                diff.truncate(diff.floor_char_boundary(1500000));
                diff.push_str("\n…");
            }
            Ok(json!(diff))
        }
        "git.filePreview" => {
            relative(path)?;
            let data = if p["working"] == true && p["status"] != "D" {
                let f = workspace::inside(root, path)?;
                ensure!(f.metadata()?.len() <= 12582912, "Image too large");
                fs::read(f)?
            } else {
                let base = if p["working"] == true {
                    "HEAD".to_owned()
                } else {
                    format!(
                        "{}{}",
                        oid(rev)?,
                        if text(p, "status").starts_with('D') {
                            "^"
                        } else {
                            ""
                        }
                    )
                };
                git(root, &["show", &format!("{base}:{path}")])?
            };
            ensure!(data.len() <= 12582912, "Image too large");
            let mime = if data.starts_with(b"\x89PNG") {
                "image/png"
            } else if data.starts_with(b"GIF8") {
                "image/gif"
            } else if data.starts_with(b"RIFF") {
                "image/webp"
            } else if data.starts_with(b"\xff\xd8") {
                "image/jpeg"
            } else {
                bail!("Unsupported image")
            };
            Ok(
                json!({"data":STANDARD.encode(&data),"mimeType":mime,"size":data.len(),"path":path,"kind":"image"}),
            )
        }
        _ => bail!("Unsupported request"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_files_and_git_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = &dir.path().canonicalize()?;
        let path = "hello 世界.txt";
        fs::write(root.join(path), "hello world")?;
        let files = files(root, "workspace.search", &json!({"query":"世界"}))?;
        assert_eq!(files["entries"][0]["path"], path);
        let part = self::files(
            root,
            "workspace.read",
            &json!({"path":path,"offset":6,"length":2}),
        )?;
        assert_eq!(part["nextOffset"], 8);
        assert_eq!(STANDARD.decode(text(&part, "data"))?, b"wo");
        assert!(self::files(root, "workspace.list", &json!({"path":".."})).is_err());
        execute(root, &json!({"action":"init"}))?;
        run(root, &["config", "user.email", "test@example.invalid"])?;
        run(root, &["config", "user.name", "Test"])?;
        run(root, &["config", "commit.gpgsign", "false"])?;
        let call = |method, p: V| request(root, "fixture", "review", method, &p);
        let change = json!({"path":path,"working":true});
        assert!(
            call("git.diff", change.clone())?
                .as_str()
                .unwrap()
                .contains("+hello world")
        );
        call("git.execute", json!({"action":"stage","paths":[path]}))?;
        assert_eq!(status(root)?["files"][0]["staged"], true);
        call("git.execute", json!({"action":"commit","message":"First"}))?;
        let info = call("git.overview", json!({}))?;
        assert_eq!(info["commits"][0]["subject"], "First");
        let rev = json!({"revision":info["commits"][0]["oid"],"path":path});
        assert_eq!(
            call("git.commitFiles", rev.clone())?["files"][0]["path"],
            path
        );
        assert!(
            call("git.diff", rev)?
                .as_str()
                .unwrap()
                .contains("+hello world")
        );
        call(
            "git.execute",
            json!({"action":"create-branch","name":"feature"}),
        )?;
        assert_eq!(status(root)?["head"], "feature");
        call(
            "git.execute",
            json!({"action":"checkout","ref":format!("refs/heads/{}",text(&info["repository"],"head"))}),
        )?;
        assert_eq!(status(root)?["head"], info["repository"]["head"]);
        Ok(())
    }
}
