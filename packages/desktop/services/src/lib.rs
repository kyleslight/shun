use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value as V, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[path = "../../../ipc/paths.rs"]
mod paths;
#[path = "../../../ipc/projection.rs"]
mod projection;
#[allow(unused_imports, dead_code)]
#[path = "../../../ipc/transport.rs"]
mod transport;
pub use paths::data as profile_dir;
use paths::*;
mod browser;
mod display;
pub use display::render_text;
mod media;
mod mobile;
mod schedule;
pub mod terminal;
pub mod workbench;
mod workspace;

fn text<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn rows(v: &V) -> impl DoubleEndedIterator<Item = &V> {
    v.as_array().into_iter().flatten()
}
fn safe(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}
fn resources() -> Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let bin = exe.parent().context("Missing executable")?;
    let packaged = bin.join(if cfg!(target_os = "macos") {
        "../Resources"
    } else {
        "Resources"
    });
    if packaged.is_dir() {
        return Ok(packaged);
    }
    #[cfg(debug_assertions)]
    return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../resources"));
    #[cfg(not(debug_assertions))]
    bail!("Missing bundled resources")
}
async fn call(method: &str, input: V) -> Result<V> {
    let path = socket();
    let mut client = match transport::dial(&path).await {
        Ok(c) => c,
        Err(_) => {
            let exe = std::env::current_exe()?;
            let mut binary = exe.with_file_name(format!("shun{}", std::env::consts::EXE_SUFFIX));
            if !cfg!(target_os = "macos") && !cfg!(debug_assertions) {
                binary = exe.with_file_name("bin").join(binary.file_name().unwrap());
            }
            if !binary.is_file() && cfg!(debug_assertions) {
                binary = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../native/target/release")
                    .join(binary.file_name().unwrap());
            }
            let mut cmd = std::process::Command::new(binary);
            use std::process::Stdio;
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000200);
            }
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                cmd.process_group(0);
            }
            let mut child = cmd
                .env_remove("SHUN_API_KEY")
                .arg("--serve")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            let mut retries = 120;
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if let Ok(c) = transport::dial(&path).await {
                    break c;
                }
                retries -= 1;
                ensure!(retries > 0, "Shun service did not start")
            }
        }
    };
    let mut bytes = serde_json::to_vec(&json!({"method":method,"input":input}))?;
    bytes.push(b'\n');
    client.write_all(&bytes).await?;
    bytes.clear();
    client.read_to_end(&mut bytes).await?;
    let mut v: V = serde_json::from_slice(&bytes)?;
    if let Some(e) = v["error"].as_str() {
        bail!("{e}")
    }
    Ok(v["result"].take())
}
#[derive(Default)]
pub struct Desktop {
    tasks: V,
    view: V,
    config: V,
    archived: bool,
    plugins: workspace::Plugins,
    devices: mobile::Devices,
    search: Option<search::Search>,
}
mod search;
impl Desktop {
    pub fn start() -> Self {
        let mut app = Self::default();
        if std::env::var_os("SHUN_HOME").is_none() && std::env::var_os("SHUN_USER_DATA").is_none() {
            tokio::spawn(browser::listen());
            app.devices.start();
        }
        app
    }
    async fn sync(&mut self, id: &str) -> Result<()> {
        if let Some(t) = self
            .tasks
            .as_array_mut()
            .and_then(|ts| ts.iter_mut().find(|t| t["id"] == id))
        {
            let c = &self.config;
            if c["providerId"].is_string()
                && c["model"].is_string()
                && (t["model"] != c["model"] || t["providerId"] != c["providerId"])
            {
                call(
                    "model.select",
                    json!({"taskId":id,"providerId":c["providerId"],"model":c["model"]}),
                )
                .await?;
                t["model"] = c["model"].clone();
                t["providerId"] = c["providerId"].clone();
            }
        }
        Ok(())
    }
    async fn open(&mut self, id: &str, update: bool) -> Result<V> {
        let mut from = 0;
        let mut refresh = !update || self.view["task"]["id"] != id;
        if !refresh {
            let mut seq = self.view["sequence"].as_u64().unwrap_or_default();
            let diff = call("task.events", json!({"taskId":id,"after":seq})).await?;
            let turns = self.view["turns"].as_array_mut().context("Missing turns")?;
            from = turns.len();
            for row in rows(&diff["events"]) {
                seq += 1;
                if row["seq"] != seq {
                    refresh = true;
                    break;
                }
                if let Some(i) = turns
                    .iter()
                    .rposition(|t| t["id"] == row["payload"]["runId"])
                {
                    from = from.min(i)
                }
                projection::project(turns, row)
            }
            self.view["sequence"] = json!(seq);
            if self.view["activeRun"].is_string()
                && self.view["activeRun"] != diff["activeRun"]
                && let Some(i) =
                    rows(&self.view["turns"]).position(|t| t["id"] == self.view["activeRun"])
            {
                from = from.min(i);
            }
            self.view["activeRun"] = diff["activeRun"].clone();
            refresh |= diff["sequence"] != seq;
        }
        if refresh {
            self.view = call("task.snapshot", json!({"taskId":id})).await?;
            from = 0;
            if safe(id)
                && let Ok(bytes) = fs::read(data().join("timelines").join(format!("{id}.json")))
                && let Ok(mut old) = serde_json::from_slice::<V>(&bytes)
            {
                for t in self.view["turns"].as_array_mut().into_iter().flatten() {
                    let key = text(t, "id").to_owned();
                    if rows(&t["timeline"]).next().is_none() && old[&key].is_array() {
                        t["timeline"] = old[&key].take()
                    }
                }
            }
        }
        if self.config.is_null() {
            self.config = call("configuration", json!({})).await?
        }
        let v = &self.view;
        let turns = rows(&v["turns"])
            .enumerate()
            .skip(from)
            .map(|(index,t)| {
                if v["task"]["purpose"] == "assistant" && index > 0 && v["turns"][index-1]["role"] == "user"
                    && !text(&v["turns"][index-1],"content").is_empty()
                    && let Some(message) = display::reaction_reply(t,id,&v["activeRun"]) {
                    return message;
                }
                display::desktop_message(
                    t,
                    id,
                    &v["activeRun"],
                    v["task"]["purpose"] == "assistant",
                )
            })
            .collect::<Vec<_>>();
        let usage = rows(&v["turns"]).rev().find_map(|t| t.get("contextUsage"));
        Ok(
            json!({"turns":turns,"from":from,"sequence":v["sequence"],"activeRun":v["activeRun"],"meter":display::meter(&self.config,usage)}),
        )
    }
    pub async fn request(&mut self, q: &V) -> Result<V> {
        let (op, id, t, s) = (text(q, "op"), text(q, "id"), &q["target"], text(q, "text"));
        let task = json!({"taskId":id});
        let target = json!({"taskId":t});
        match op {
            "list" => {
                if let Some(v) = q["enabled"].as_bool() {
                    self.archived = v
                }
                self.tasks = call("task.list", json!({"includeArchived":self.archived})).await?;
                Ok(display::sidebar(&self.tasks, self.plugins.revision()))
            }
            "search" => Ok(search::run(&mut self.search, s, &self.tasks)),
            "end-search" => {
                self.search = None;
                Ok(json!(true))
            }
            "open" | "update" => self.open(id, op == "update").await,
            "close" => {
                self.view = V::Null;
                Ok(json!(true))
            }
            "workspace" | "review" | "browse" | "patch" => {
                ensure!(self.view["task"]["id"] == id, "Changed task");
                self.plugins.workspace(&self.view["task"], op, t).await
            }
            "browser-preview" => {
                ensure!(self.view["task"]["id"] == id, "Changed task");
                call("preview.open", task).await
            }
            "plugins" => self.plugins.list(t),
            "hub-close" => Ok(json!(true)),
            "devices" | "pair" | "connect" | "disconnect" | "forget" => {
                self.devices.request(q).await
            }
            "skills" | "palette" | "toggle-skill" | "install-skill" => {
                if op == "toggle-skill" {
                    call("skill.toggle", json!({"id":t,"enabled":q["enabled"]})).await?;
                }
                if op == "install-skill" {
                    call("skill.install", json!({"source":s})).await?;
                }
                let mut v = call("skill.list", task).await?;
                if op == "palette"
                    && let Some(a) = v.as_array_mut()
                {
                    a.retain(|x| x["enabled"] == true)
                }
                Ok(v)
            }
            "create" => {
                Ok(call("task.create", json!({"workspace":q["workspace"]})).await?["id"].take())
            }
            "assistant" => Ok(call("assistant.open", json!({})).await?["id"].take()),
            "archive" | "restore" | "delete" => call(&format!("task.{op}"), target).await,
            "rename" => call("task.rename", json!({"taskId":t,"title":s})).await,
            "stop" => call("task.stop", task).await,
            "tool" => {
                ensure!(self.view["task"]["id"] == id, "Changed task");
                display::tool(&self.view, s, t)
            }
            "logs" => call("background.read", json!({"taskId":id,"id":t})).await,
            "background" | "stop-process" => {
                if op == "stop-process" {
                    call("background.stop", json!({"taskId":id,"id":t})).await?;
                }
                call("background.list", json!({})).await
            }
            "overview" | "edit-memory" => {
                if op == "edit-memory" {
                    call(
                        "assistant.memory.update",
                        json!({"id":t,"text":s,"remove":q["remove"]}),
                    )
                    .await?;
                }
                schedule::overview(q).await
            }
            "preferences" => {
                let v = call(&format!("preferences.{s}"), t.clone()).await?;
                Ok(display::preferences(v))
            }
            "publisher" => call(&format!("publisher.{s}"), t.clone()).await,
            "probe-model" | "discover" => {
                call(
                    if op == "discover" {
                        "provider.models"
                    } else {
                        "provider.test"
                    },
                    json!({"id":q["providerId"],"model":q["model"]}),
                )
                .await
            }
            "catalog" => Ok(serde_json::from_str(include_str!("catalog.json"))?),
            "model" | "choose" | "remove-connection" | "add-connection" => {
                let mut provider = q["providerId"].clone();
                if op == "remove-connection" {
                    call("provider.remove", json!({"id":provider})).await?;
                }
                if op == "add-connection" {
                    ensure!(!text(q, "model").trim().is_empty(), "Model required");
                    let before = call("configuration", json!({})).await?;
                    let after = call("provider.save", t.clone()).await?;
                    provider = rows(&after["providers"])
                        .find(|p| !rows(&before["providers"]).any(|v| v["id"] == p["id"]))
                        .context("Connection unavailable")?["id"]
                        .clone();
                }
                let select = op == "choose" || op == "add-connection";
                if select {
                    call(
                        "model.select",
                        json!({"providerId":provider,"model":q["model"]}),
                    )
                    .await?;
                }
                self.config = call("configuration", json!({})).await?;
                if select && !id.is_empty() {
                    self.sync(id).await?;
                }
                Ok(display::models(&self.config))
            }
            "retry" => {
                let snapshot = call("task.snapshot", task).await?;
                let request = retry_request(&snapshot, id, text(q, "target"))?;
                self.config = call("configuration", json!({})).await?;
                self.sync(id).await?;
                call("task.send", request).await
            }
            "send" => {
                let mut content = s.to_string();
                if q["skill"].is_object() {
                    let skills = call("skill.list", task).await?;
                    let a = rows(&skills)
                        .find(|a| a["enabled"] == true && a["id"] == q["skill"]["id"])
                        .context("Missing skill")?;
                    content = format!(
                        "/skill:{} {}",
                        text(
                            a,
                            if a["origin"] == "plugin" {
                                "id"
                            } else {
                                "name"
                            }
                        ),
                        s.trim()
                    );
                }
                self.config = call("configuration", json!({})).await?;
                let mode = &q["mode"];
                if !mode.is_string() {
                    self.sync(id).await?;
                }
                let mut ids = vec![];
                for file in rows(&q["files"]) {
                    let p = Path::new(file.as_str().context("Invalid file")?);
                    let m = p.metadata()?;
                    ensure!(m.is_file() && m.len() <= 20_000_000, "Invalid file");
                    ids.push(call("attachment.add",json!({"taskId":id,"name":p.file_name().and_then(|n|n.to_str()),"data":STANDARD.encode(fs::read(p)?)})).await?["id"].take());
                }
                call(
                    if mode.is_string() {
                        "task.input"
                    } else {
                        "task.send"
                    },
                    json!({"taskId":id,"text":content,"mode":mode,"attachments":ids}),
                )
                .await
            }
            _ if op.starts_with("project-") => workspace::project(q).await,
            _ if op.starts_with("schedule") => schedule::request(q).await,
            _ => bail!("Unknown request"),
        }
    }
}

pub struct Runtime {
    app: Desktop,
    executor: tokio::runtime::Runtime,
}
impl Runtime {
    pub fn new() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let executor = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Desktop services");
        let app = {
            let _scope = executor.enter();
            Desktop::start()
        };
        Self { app, executor }
    }
    pub fn discover(&self, id: V, done: impl FnOnce(V) + Send + 'static) {
        self.executor.spawn(async move {
            done(
                call("provider.models", json!({"id":id}))
                    .await
                    .unwrap_or(V::Null),
            );
        });
    }
    pub fn request(&mut self, q: &V) -> Result<V> {
        self.executor.block_on(self.app.request(q))
    }
}
impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}

pub fn preview_socket() -> PathBuf {
    home().join("desktop-preview.sock")
}
pub fn task_directory(id: &str, workspace: &str) -> PathBuf {
    if workspace.is_empty() {
        root().join("standalone").join(id)
    } else {
        workspace.into()
    }
}

// Reuse task-owned attachments, including uploads from another device.
fn retry_request(snapshot: &V, id: &str, failed: &str) -> Result<V> {
    ensure!(
        snapshot["activeRun"].is_null() && safe(failed),
        "Task changed"
    );
    let mut turns = rows(&snapshot["turns"]).rev();
    let reply = turns.next().context("Missing reply")?;
    ensure!(
        reply["role"] == "assistant"
            && reply["error"] == true
            && reply["id"] == failed
            && reply["backgroundUpdate"].is_null(),
        "Task changed"
    );
    let user = turns.next().context("Missing message")?;
    ensure!(user["role"] == "user", "Missing message");
    let ids = rows(&user["attachments"])
        .map(|a| &a["id"])
        .collect::<Vec<_>>();
    Ok(json!({"taskId":id,"text":user["content"],"attachments":ids,
        "messageId":format!("retry-{failed}")}))
}

#[test]
fn retry_preserves_uploads_and_rejects_stale_clicks() {
    let mut snapshot = json!({"turns":[{"role":"user","content":"看图","attachments":[{"id":"mobile"}]},
        {"role":"assistant","id":"failed","error":true}]});
    let req = retry_request(&snapshot, "task", "failed").unwrap();
    assert_eq!(req["text"], "看图");
    assert_eq!(req["attachments"], json!(["mobile"]));
    assert_eq!(req, retry_request(&snapshot, "task", "failed").unwrap());
    assert!(retry_request(&snapshot, "task", "older").is_err());
    snapshot["activeRun"] = json!("other");
    assert!(retry_request(&snapshot, "task", "failed").is_err());
    snapshot["activeRun"] = V::Null;
    snapshot["turns"][1]["error"] = json!(false);
    assert!(retry_request(&snapshot, "task", "failed").is_err());
}
