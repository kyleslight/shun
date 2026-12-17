use super::*;
use notify::{RecursiveMode, Watcher};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
#[path = "../../../ipc/plugins.rs"]
mod catalog;
pub(crate) use catalog::inside;
use catalog::*;
pub fn watcher(rev: Arc<AtomicU64>) -> Result<notify::RecommendedWatcher> {
    let mut w = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        if !ev.is_ok_and(|e| e.kind.is_access()) {
            rev.fetch_add(1, Ordering::Relaxed);
        }
    })?;
    for dir in roots()? {
        if !dir.exists() {
            fs::create_dir_all(&dir)?
        }
        w.watch(&dir, RecursiveMode::Recursive)?;
    }
    Ok(w)
}
#[derive(Default)]
pub struct Plugins {
    rev: Arc<AtomicU64>,
    watch: Option<notify::RecommendedWatcher>,
}
pub fn capabilities() -> Result<V> {
    let items = packages()?;
    let files = permits(
        &items,
        "file-manager",
        "file-manager.browser",
        "workspace.read",
    ) && permits(
        &items,
        "file-manager",
        "file-manager.browser",
        "workspace.reveal",
    );
    let review = permits(
        &items,
        "git-workbench",
        "git-workbench.history",
        "workspace.git.read",
    );
    Ok(
        json!({"preview":preview(&items),"files":files,"review":review,"terminal":permits(&items,"terminal","terminal.main","workspace.process")}),
    )
}
pub fn terminal_allowed() -> bool {
    packages().is_ok_and(|v| permits(&v, "terminal", "terminal.main", "workspace.process"))
}
impl Plugins {
    pub fn revision(&mut self) -> u64 {
        if self.watch.is_none() {
            self.watch = watcher(self.rev.clone()).ok()
        }
        self.rev.load(Ordering::Relaxed)
    }
    pub fn list(&mut self, known: &V) -> Result<V> {
        let revision = self.revision();
        if known == revision && self.watch.is_some() {
            return Ok(json!({"revision":revision}));
        }
        let mut entries = vec![];
        for (mut v, dir) in packages()? {
            if let Ok(p) = inside(&dir, text(&v, "icon"))
                && p.is_file()
                && p.metadata()?.len() < 1_000_000
            {
                let ext = p.extension().unwrap_or_default().to_string_lossy();
                v["asset"] = if ext == "svg" {
                    json!({"svg":fs::read_to_string(&p)?})
                } else {
                    json!({"format":ext,"bytes":fs::read(&p)?})
                }
            }
            v["permissions"] = V::Array(
                rows(&v["permissions"])
                    .map(|p| p["reason"].clone())
                    .collect(),
            );
            entries.push(v)
        }
        Ok(json!({"revision":revision,"entries":entries}))
    }
    pub async fn workspace(&mut self, task: &V, op: &str, t: &V) -> Result<V> {
        let path = text(task, "workspace");
        let mut info = capabilities()?;
        let standalone = path.is_empty();
        let root = if standalone {
            let id = text(task, "id");
            ensure!(safe(id), "Invalid task");
            root().join("standalone").join(id)
        } else {
            PathBuf::from(path)
        };
        info["previewEnabled"] = info["preview"].clone();
        info["preview"] = json!(
            info["preview"] == true && inside(&root, "index.html").is_ok_and(|p| p.is_file())
        );
        if standalone {
            ensure!(op == "workspace", "Select a project first");
            // A task's private output directory is only a preview source.
            return Ok(
                json!({"preview":info["preview"],"previewEnabled":info["previewEnabled"],"terminal":false,"review":false,"files":false}),
            );
        }
        let root = root.canonicalize()?;
        let files = info["files"] == true;
        let review = info["review"] == true;
        let path = t.as_str().unwrap_or_default();
        if op == "browse" {
            ensure!(files, "Files unavailable");
            let dir = inside(&root, path)?;
            let mut entries = vec![];
            for f in fs::read_dir(&dir)?.flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || f.file_type()?.is_symlink() {
                    continue;
                }
                entries.push(json!({"name":name,"path":f.path(),"kind":if f.file_type()?.is_dir(){"directory"}else{"file"}}))
            }
            entries.sort_by_key(|v| (v["kind"] != "directory", text(v, "name").to_lowercase()));
            return Ok(
                json!({"path":dir,"parent":if dir!=root{dir.parent()}else{None},"entries":entries}),
            );
        }
        if !review {
            ensure!(op == "workspace", "Changes unavailable");
            return Ok(info);
        }
        let git = |args: &[&str]| {
            let mut c = tokio::process::Command::new("git");
            c.current_dir(&root)
                .args(["--no-optional-locks", "--literal-pathspecs"])
                .args(args)
                .kill_on_drop(true);
            c
        };
        let Ok(out) = git(&[
            "status",
            "--porcelain=v1",
            "--branch",
            "-z",
            "--untracked-files=all",
        ])
        .output()
        .await
        else {
            return baseline(&root, task, op, path, info);
        };
        if !out.status.success() {
            return baseline(&root, task, op, path, info);
        }
        let mut entries = String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .into_iter();
        let header = entries.next().unwrap_or_default();
        let head = header
            .trim_start_matches("## ")
            .trim_start_matches("No commits yet on ")
            .split("...")
            .next()
            .unwrap_or("");
        info["head"] = json!(head);
        for key in ["ahead", "behind"] {
            info[key] = json!(
                header
                    .split_once(&format!("{key} "))
                    .and_then(|(_, s)| s
                        .split(|c: char| !c.is_ascii_digit())
                        .next()?
                        .parse::<u64>()
                        .ok())
                    .unwrap_or(0)
            )
        }
        let mut changes = vec![];
        while let Some(row) = entries.next() {
            let Some(name) = row.get(3..) else { continue };
            let code = row[..2].trim();
            if code.contains(['R', 'C']) {
                entries.next();
            }
            changes.push(json!({"path":name,"status":if code=="??"{"A"}else{code}}))
        }
        info["count"] = json!(changes.len());
        if op == "patch" {
            let item = changes
                .iter()
                .find(|v| v["path"] == path)
                .context("Change unavailable")?;
            let mut diff = git(&["diff", "--no-ext-diff", "--no-textconv", "HEAD", "--", path])
                .output()
                .await?;
            if (diff.stdout.is_empty() || !diff.status.success()) && item["status"] == "A" {
                let f = inside(&root, path)?;
                ensure!(
                    f.is_file() && f.metadata()?.len() < 2_000_000,
                    "Preview too large"
                );
                return Ok(json!(
                    fs::read_to_string(f).unwrap_or_else(|_| "Binary file".into())
                ));
            }
            diff.stdout.truncate(2_000_000);
            return Ok(json!(String::from_utf8_lossy(&diff.stdout)));
        }
        if op == "review" {
            info["changes"] = V::Array(changes)
        }
        Ok(info)
    }
}
pub(crate) fn baseline(root: &Path, task: &V, op: &str, path: &str, mut info: V) -> Result<V> {
    let id = text(task, "id");
    ensure!(safe(id), "Invalid task");
    let p = data()
        .join("workspace-baselines")
        .join(format!("{id}.json"));
    if op == "workspace" && p.exists() {
        return Ok(info);
    }
    let mut files = serde_json::Map::new();
    let mut dirs = vec![root.to_owned()];
    let mut budget = 64_000_000u64;
    while let Some(dir) = dirs.pop() {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let ty = item.file_type()?;
            let name = item.file_name();
            if matches!(
                name.to_str(),
                Some(
                    ".git"
                        | "node_modules"
                        | "dist"
                        | "target"
                        | "build"
                        | ".venv"
                        | "__pycache__"
                        | ".next"
                        | ".cache"
                        | "coverage"
                )
            ) {
                continue;
            }
            if ty.is_dir() {
                dirs.push(item.path())
            } else if ty.is_file() && item.metadata()?.len() <= 1_000_000 {
                let Ok(s) = fs::read_to_string(item.path()) else {
                    continue;
                };
                budget = budget
                    .checked_sub(s.len() as u64)
                    .context("Workspace too large")?;
                files.insert(
                    item.path()
                        .strip_prefix(root)?
                        .to_string_lossy()
                        .into_owned(),
                    V::String(s),
                );
            }
        }
    }
    if !p.exists() {
        fs::create_dir_all(p.parent().unwrap())?;
        let f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&p)?;
        serde_json::to_writer(
            f,
            &json!({"workspace":root,"files":files,"capturedAt":jiff::Timestamp::now().as_millisecond()}),
        )?;
    }
    let prev = document(&p)?;
    ensure!(prev["workspace"] == json!(root), "Different workspace");
    let old = prev["files"].as_object().context("Missing baseline")?;
    if op == "patch" {
        let a = old.get(path).and_then(V::as_str).unwrap_or_default();
        let b = files.get(path).and_then(V::as_str).unwrap_or_default();
        return Ok(json!(
            similar::TextDiff::from_lines(a, b)
                .unified_diff()
                .header(path, path)
                .to_string()
        ));
    }
    let changes=old.keys().chain(files.keys()).collect::<std::collections::BTreeSet<_>>().into_iter().filter(|p|old.get(*p)!=files.get(*p)).map(|p|json!({"path":p,"status":if !old.contains_key(p){"A"}else if !files.contains_key(p){"D"}else{"M"}})).collect::<Vec<_>>();
    info["count"] = json!(changes.len());
    info["changes"] = V::Array(changes);
    Ok(info)
}
pub async fn project(q: &V) -> Result<V> {
    let op = text(q, "op");
    let target = text(q, "target");
    ensure!(!target.is_empty(), "Missing project");
    let tasks = call("task.list", json!({"includeArchived":true})).await?;
    let members = rows(&tasks)
        .filter(|t| t["workspace"] == target && t["purpose"].is_null())
        .collect::<Vec<_>>();
    ensure!(
        !members.is_empty() && members.iter().all(|t| t["activeRun"].is_null()),
        "Busy project"
    );
    let mut ids = members.iter().map(|t| text(t, "id")).collect::<Vec<_>>();
    ids.sort();
    if op == "project-review" {
        return Ok(json!(ids));
    }
    if op == "project-delete" {
        ensure!(q["confirmed"] == json!(ids), "Project changed");
        let jobs = call("background.list", json!({})).await?;
        ensure!(
            !rows(&jobs).any(|j| ids.contains(&text(j, "taskId"))
                && matches!(text(j, "state"), "running" | "starting" | "stopping")),
            "Project busy"
        )
    }
    ensure!(
        matches!(op, "project-delete" | "project-archive" | "project-restore"),
        "Unknown action"
    );
    for t in members {
        if op != "project-delete" && t["archivedAt"].is_number() == (op == "project-archive") {
            continue;
        }
        call(&format!("task.{}", &op[8..]), json!({"taskId":t["id"]})).await?;
    }
    Ok(json!(ids))
}

pub(crate) fn can_use(view: &str, method: &str) -> Result<()> {
    let items = packages()?;
    let allowed = match view {
        "browse" => permits(
            &items,
            "file-manager",
            "file-manager.browser",
            "workspace.read",
        ),
        "review" => permits(
            &items,
            "git-workbench",
            "git-workbench.history",
            if method == "git.execute" {
                "workspace.git.write"
            } else {
                "workspace.git.read"
            },
        ),
        _ => false,
    };
    ensure!(allowed, "Plugin unavailable");
    Ok(())
}
