use super::*;
use std::io::{BufRead, Write};
pub fn read(path: impl AsRef<Path>) -> Result<V> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub fn optional(path: impl AsRef<Path>, fallback: V) -> Result<V> {
    match fs::read(path) {
        Ok(b) => Ok(serde_json::from_slice(&b)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(fallback),
        Err(e) => Err(e.into()),
    }
}
pub fn save(path: impl AsRef<Path>, v: &V) -> Result<()> {
    let p = path.as_ref();
    let dir = p.parent().context("Invalid path")?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(uid());
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    let mut f = options.write(true).create_new(true).open(&tmp)?;
    serde_json::to_writer(&mut f, v)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, p)?;
    Ok(())
}
pub struct Live {
    pub run: String,
    pub cancel: watch::Sender<bool>,
    pub queue: std::collections::VecDeque<V>,
}
pub struct State {
    pub maintenance: maintenance::Queue,
    pub prefixes: HashMap<String, session::Prefix>,
    pub tasks: HashMap<String, V>,
    pub config: V,
    pub active: HashMap<String, Live>,
    pub hosts: HashMap<String, preview_host::Host>,
    pub previews: HashMap<String, preview::Page>,
    pub preview_locks: HashMap<String, std::sync::Weak<tokio::sync::Mutex<()>>>,
    pub jobs: HashMap<String, V>,
    pub stopping: bool,
    pub checkpoints: HashMap<String, continuity::Checkpoint>,
    pub histories: HashMap<String, Vec<V>>,
    pub events: HashMap<String, Vec<V>>,
    pub memories: V,
    pub schedules: V,
}
fn events_file(id: &str) -> PathBuf {
    home().join("events").join(format!("{id}.jsonl"))
}
fn replay(path: &Path) -> Result<Vec<V>> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let mut rows = vec![];
    for line in std::io::BufReader::new(fs::File::open(path)?).lines() {
        let line = line?;
        if !line.trim().is_empty() {
            rows.push(serde_json::from_str(&line)?)
        }
    }
    Ok(rows)
}
#[path = "../../ipc/projection.rs"]
mod projection;
pub use projection::project;
impl State {
    pub fn busy(&self) -> bool {
        self.jobs.values().any(|j| j["state"] == "running")
    }
    pub fn load() -> Result<Self> {
        fs::create_dir_all(home().join("events"))?;
        let mut old = optional(data().join("state.json"), json!({}))?;
        let local = optional(root().join("service/state.json"), json!({}))?;
        let mut config = old["settings"].take();
        if !config.is_object() {
            config = local["settings"].clone()
        }
        if !config.is_object() {
            config = json!({"providers":[],"providerId":"","model":"","contextWindow":32768,"maxTokens":8192})
        }
        let shared = optional(root().join("providers.json"), V::Null)?;
        if let Some(c) = shared["config"].as_object() {
            for (k, v) in c {
                config[k] = v.clone()
            }
        }
        let mut config = optional(home().join("settings.json"), config)?;
        deployment::restore(&mut config);
        let mut tasks = HashMap::new();
        let mut histories = HashMap::new();
        if let Some(rows) = old["tasks"].as_array_mut() {
            for t in rows {
                let id = text(t, "id").to_owned();
                if !safe(&id) || t["conversationSource"] == "service" {
                    continue;
                }
                let V::Array(turns) = t["turns"].take() else {
                    continue;
                };
                let mut meta = json!({});
                for k in [
                    "id",
                    "title",
                    "workspace",
                    "createdAt",
                    "updatedAt",
                    "archivedAt",
                    "purpose",
                    "assistantPaused",
                    "assignment",
                    "assistantReport",
                    "assistantFollowUps",
                    "parentTaskId",
                    "scheduleId",
                    "model",
                ] {
                    if !t[k].is_null() {
                        meta[k] = t[k].clone()
                    }
                }
                meta["hasMessages"] = json!(!turns.is_empty());
                meta["providerId"] = config["providerId"].clone();
                meta["imported"] = json!(true);
                histories.insert(id.clone(), turns);
                tasks.insert(id, meta);
            }
        }
        for t in local["tasks"].as_array().into_iter().flatten() {
            let id = text(t, "id");
            if safe(id) {
                let mut m = t.clone();
                m["local"] = json!(true);
                tasks.insert(id.to_owned(), m);
            }
        }
        let mut events = HashMap::new();
        for row in fs::read_dir(home().join("events"))? {
            let p = row?.path();
            if p.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let id = p.file_stem().unwrap().to_string_lossy().to_string();
            ensure!(safe(&id), "Invalid task ID");
            let rows = replay(&p)?;
            for row in &rows {
                let p = &row["payload"];
                if p["type"] == "metadata" {
                    tasks.insert(id.clone(), p["task"].clone());
                } else if p["type"] == "request"
                    && let Some(t) = tasks.get_mut(&id)
                {
                    t["hasMessages"] = json!(true);
                    t["updatedAt"] = row["at"].clone();
                    if t["title"] == "New task" {
                        t["title"] = json!(text(p, "text").chars().take(65).collect::<String>())
                    }
                }
            }
            events.insert(id, rows);
        }
        tasks.retain(|_, t| t["deleted"] != true);
        let memories = optional(
            home().join("memory.json"),
            optional(root().join("assistant-memory.json"), json!([]))?,
        )?;
        let mut schedules = optional(
            home().join("schedules.json"),
            optional(data().join("local-schedules.json"), json!({"schedules":[]}))?,
        )?;
        for r in schedules["schedules"].as_array_mut().into_iter().flatten() {
            if r["lastStatus"] == "running" {
                r["lastStatus"] = json!("failed")
            }
        }
        let checkpoints = histories
            .iter()
            .filter(|(id, _)| tasks.get(*id).is_some_and(|t| t["purpose"] == "assistant"))
            .filter_map(|(id, turns)| continuity::load(id, turns).map(|c| (id.clone(), c)))
            .collect();
        Ok(Self {
            checkpoints,
            maintenance: Default::default(),
            prefixes: Default::default(),
            tasks,
            config,
            histories,
            events,
            memories,
            schedules,
            active: HashMap::new(),
            hosts: HashMap::new(),
            previews: HashMap::new(),
            preview_locks: HashMap::new(),
            jobs: HashMap::new(),
            stopping: false,
        })
    }
    pub fn event(&mut self, id: &str, p: V) -> Result<()> {
        ensure!(safe(id) && self.tasks.contains_key(id), "Unknown task");
        let rows = self.events.entry(id.to_owned()).or_default();
        let row = json!({"at":now(),"taskId":id,"seq":rows.len()+1,"payload":p});
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(events_file(id))?;
        let mut bytes = serde_json::to_vec(&row)?;
        bytes.push(b'\n');
        file.write_all(&bytes)?;
        if p["type"] == "request" {
            let t = self.tasks.get_mut(id).unwrap();
            t["hasMessages"] = json!(true);
            t["updatedAt"] = row["at"].clone();
            if t["title"] == "New task" {
                let title = text(&p, "text").chars().take(65).collect::<String>();
                t["title"] = json!(if title.is_empty() {
                    text(&p["attachments"][0], "name").to_owned()
                } else {
                    title
                })
            }
        }
        rows.push(row);
        Ok(())
    }
    pub fn meta(&self, id: &str) -> Result<V> {
        let mut t = self.tasks.get(id).context("Task not found")?.clone();
        t["sequence"] = json!(self.events.get(id).map_or(0, Vec::len));
        if let Some(a) = self.active.get(id) {
            t["activeRun"] = json!(a.run)
        }
        Ok(t)
    }
    pub fn list(&self, archived: bool) -> V {
        let mut all: Vec<_> = self
            .tasks
            .iter()
            .filter(|(_, t)| {
                t["purpose"] != "background"
                    && t["hasMessages"] != false
                    && (archived || !t["archivedAt"].is_number())
            })
            .filter_map(|(id, _)| self.meta(id).ok())
            .collect();
        all.sort_by_key(|t| std::cmp::Reverse(t["updatedAt"].as_u64()));
        V::Array(all)
    }
    pub fn create(&mut self, workspace: &str, assistant: bool) -> Result<V> {
        let id = if assistant {
            "shun-personal-assistant".to_owned()
        } else {
            uid()
        };
        if self.tasks.contains_key(&id) {
            return self.meta(&id);
        }
        ensure!(
            workspace.is_empty() || Path::new(workspace).is_dir(),
            "Choose a directory"
        );
        let mut t = json!({"id":id,"workspace":workspace,"title":"New task","hasMessages":false,"providerId":self.config["providerId"],"model":self.config["model"],"createdAt":now(),"updatedAt":now()});
        if assistant {
            t["purpose"] = json!("assistant");
            t["title"] = json!("Shun")
        }
        self.tasks.insert(id.clone(), t.clone());
        self.event(&id, json!({"type":"metadata","task":t}))?;
        Ok(t)
    }
    pub fn change(&mut self, id: &str, method: &str, i: &V) -> Result<V> {
        let mut t = self.tasks.get(id).context("Unknown task")?.clone();
        match method {
            "task.delete" => {
                ensure!(
                    !self.active.contains_key(id) && t["purpose"] != "assistant",
                    "Cannot remove this task"
                );
                t["deleted"] = json!(true)
            }
            "task.trust" => t["trusted"] = i["trusted"].clone(),
            "task.rename" => {
                ensure!(!text(i, "title").trim().is_empty(), "Enter a title");
                t["title"] = i["title"].clone()
            }
            "task.restore" => t["archivedAt"] = V::Null,
            "task.archive" => t["archivedAt"] = json!(now()),
            "model.select" => {
                t["providerId"] = i["providerId"].clone();
                t["model"] = i["model"].clone()
            }
            _ => bail!("Unknown task operation"),
        }
        self.event(id, json!({"type":"metadata","task":t}))?;
        if t["deleted"] == true {
            self.previews.remove(id);
            self.hosts.remove(id);
            self.tasks.remove(id);
            self.histories.remove(id);
            self.checkpoints.remove(id);
        } else {
            self.tasks.insert(id.to_owned(), t);
        }
        Ok(json!(true))
    }
    pub fn snapshot(&self, id: &str, after: Option<u64>) -> Result<V> {
        let t = self.meta(id)?;
        let rows = self.events.get(id).map(Vec::as_slice).unwrap_or_default();
        let mut v = json!({"task":t,"sequence":rows.len()});
        if t["activeRun"].is_string() {
            v["activeRun"] = t["activeRun"].clone()
        }
        if let Some(n) = after {
            v["events"] = V::Array(rows.get(n as usize..).unwrap_or_default().iter().map(|row|{
                if row["payload"]["type"]=="round" {json!({"seq":row["seq"],"at":row["at"],"taskId":id,"payload":{"type":"checkpoint"}})}else{row.clone()}
            }).collect());
            return Ok(v);
        }
        let mut turns = self.imported(id, &t)?;
        for row in rows {
            project(&mut turns, row)
        }
        v["turns"] = V::Array(turns);
        Ok(v)
    }
    pub fn imported(&self, id: &str, t: &V) -> Result<Vec<V>> {
        let mut turns = self.histories.get(id).cloned().unwrap_or_default();
        if t["local"] == true {
            for row in replay(&root().join("service/events").join(format!("{id}.jsonl")))? {
                project(&mut turns, &row)
            }
        }
        Ok(turns)
    }
}
pub fn attach(id: &str, name: &str, bytes: &[u8]) -> Result<V> {
    ensure!(
        safe(id) && !bytes.is_empty() && bytes.len() <= 20_000_000,
        "Choose a file up to 20 MB"
    );
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        "application/octet-stream"
    };
    let item = uid();
    let dir = home().join("attachments").join(id).join(&item);
    fs::create_dir_all(&dir)?;
    let mut meta = json!({"id":item,"taskId":id,"name":Path::new(name).file_name().and_then(|s|s.to_str()).context("Invalid file name")?,"mimeType":mime,"kind":if mime.starts_with("image/"){"image"}else{"file"},"size":bytes.len()});
    if mime.starts_with("image/")
        && let Ok((w, h)) = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()?
            .into_dimensions()
    {
        meta["width"] = json!(w);
        meta["height"] = json!(h);
    }
    fs::write(dir.join("content"), bytes)?;
    save(dir.join("metadata.json"), &meta)?;
    Ok(meta)
}
