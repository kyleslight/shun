#[path = "../../ipc/transport.rs"]
mod transport;
#[cfg(unix)]
use std::os::unix::{
    fs::{OpenOptionsExt, PermissionsExt},
    process::CommandExt,
};
use transport::{Client, Server, dial};
mod deployment;
mod encoding;
mod provider;
mod preview;
mod preview_host;
mod plugin_package;
mod publisher;
mod sites;
#[path = "../../ipc/plugins.rs"]
mod plugins;
fn resources() -> Result<PathBuf> {
    let exe = env::current_exe()?.canonicalize()?;
    let bin = exe.parent().context("Missing executable")?;
    for path in [bin.join("../Resources"), bin.join("Resources")] {
        if path.is_dir() { return Ok(path); }
    }
    #[cfg(debug_assertions)]
    return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources"));
    #[cfg(not(debug_assertions))]
    bail!("No bundled resources")
}
mod delegation;
mod vault;
mod browser;
mod recall;
mod research;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde_json::{Value as V, json};
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, watch},
};
mod continuity;
mod discovery;
mod context_view;
mod kernel;
mod schedules;
mod session;
mod maintenance;
mod settings;
mod store;
mod tools;
mod tui;
mod web;
use store::*;
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn text<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 120
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
#[path = "../../ipc/paths.rs"]
mod paths;
use paths::*;
async fn exchange(mut stream: Client, request: V) -> Result<V> {
    let mut bytes = serde_json::to_vec(&request)?;
    bytes.push(b'\n');
    stream.write_all(&bytes).await?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).await?;
    let mut reply: V = serde_json::from_str(&line).context("Lost connection to Shun")?;
    if let Some(e) = reply["error"].as_str() {
        bail!("{e}")
    }
    Ok(reply["result"].take())
}
async fn connect() -> Result<Client> {
    if let Ok(s) = dial(&socket()).await {
        return Ok(s);
    }
    let mut c = std::process::Command::new(env::current_exe()?);
    use std::process::Stdio;
    c.env_remove("SHUN_API_KEY")
        .arg("--serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    c.process_group(0);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000200);
    }
    c.spawn()?;
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(40)).await;
        if let Ok(s) = dial(&socket()).await {
            return Ok(s);
        }
    }
    bail!("Shun service could not start")
}
async fn call(method: &str, input: V) -> Result<V> {
    exchange(connect().await?, json!({"method":method,"input":input})).await
}
type Shared = Arc<Mutex<State>>;
async fn dispatch(db: Shared, method: &str, mut input: V) -> Result<V> {
    let id = text(&input, "taskId").to_owned();
    if matches!(method, "configuration" | "model.select") {
        deployment::refresh(&db, false).await;
    }
    match method {
        "hello" => Ok(
            json!({"protocol":2,"pid":std::process::id(),"version":env!("SHUN_BUNDLE_VERSION"),"engine":"rust"}),
        ),
        "task.send" | "task.input" => session::submit(db, &id, input, method == "task.input").await,
        m if m.starts_with("publisher.")=>publisher::request(m,&input).await,
        "preview.open" => {
            ensure!(preview::enabled(), "Browser Preview unavailable");
            let task = db.lock().unwrap().meta(&id)?;
            let cwd = tools::working(&task);
            let args = json!({"url":"index.html","include":["dom","console","network","performance"],"screenshot":true});
            let mut snapshot = preview::execute(&db,&id,&cwd,"browser_debug",&args).await?;
            if let Some(path) = snapshot["screenshot"].as_str() {
                let bytes = fs::read(path)?;
                let _ = fs::remove_file(path);
                snapshot["screenshot"] = json!(B64.encode(bytes));
            }
            Ok(snapshot)
        }
        "vault.resolve" => vault::resolve(&input),
        "task.stop" => {
            session::stop(&db, &id).await?;
            Ok(json!(true))
        }
        "schedule.run" => schedules::launch(db, text(&input, "id"), true).await,
        "provider.models" | "provider.test" => settings::probe(db, method, input).await,
        _ => {
            let mut s = db.lock().unwrap();
            ensure!(!s.stopping, "Shun is stopping");
            match method.strip_prefix("conversation.").unwrap_or(method) {
                "service.stop" => {
                    ensure!(s.active.is_empty() && !s.busy(), "Tasks are running");
                    s.stopping = true;
                    Ok(json!(true))
                }
                "task.list" => Ok(s.list(input["includeArchived"] == true)),
                "task.create" => s.create(text(&input, "workspace"), false),
                "assistant.open" => s.create("", true),
                "task.snapshot" | "task.events" => s.snapshot(
                    &id,
                    if method == "task.events" {
                        Some(input["after"].as_u64().unwrap_or(0))
                    } else {
                        None
                    },
                ),
                "task.rename" | "task.archive" | "task.restore" | "task.delete" | "task.trust" => {
                    s.change(&id, method, &input)
                }
                "attachment.add" => {
                    ensure!(s.tasks.contains_key(&id), "Unknown task");
                    let bytes = B64.decode(text(&input, "data"))?;
                    store::attach(&id, text(&input, "name"), &bytes)
                }
                "schedule.create" | "schedule.update" | "schedule.remove" => {
                    schedules::edit(&mut s, method, &input)
                }
                "background.list" => Ok(V::Array(s.jobs.values().cloned().collect())),
                "background.read" | "background.stop" => tools::job(&mut s, method, &input),
                m => settings::request(&mut s, m, &mut input),
            }
        }
    }
}
async fn handle_connection(
    stream: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    state: Shared,
    exit: mpsc::Sender<()>,
) {
    let (r, mut w) = tokio::io::split(stream);
    let mut line = String::new();
    if BufReader::new(tokio::io::AsyncReadExt::take(r, 32_000_000))
        .read_line(&mut line)
        .await
        .is_err()
    {
        return;
    }
    let Ok(mut req) = serde_json::from_str::<V>(&line) else {
        return;
    };
    let input = req["input"].take();
    let method = text(&req, "method");
    let result = dispatch(state, method, input).await;
    let stop = method == "service.stop" && result.is_ok();
    let response = match result {
        Ok(v) => json!({"result":v}),
        Err(e) => json!({"error":e.to_string()}),
    };
    let _ = w.write_all(response.to_string().as_bytes()).await;
    let _ = w.shutdown().await;
    if stop {
        let _ = exit.send(()).await;
    }
}
async fn serve() -> Result<()> {
    fs::create_dir_all(home())?;
    let meta = fs::symlink_metadata(home())?;
    ensure!(meta.is_dir(), "Invalid profile");
    #[cfg(unix)]
    fs::set_permissions(home(), fs::Permissions::from_mode(0o700))?;
    let lock = fs::File::create(home().join("owner"))?;
    lock.try_lock().context("Shun already running")?;
    if socket().exists() {
        fs::remove_file(socket())?
    }
    let db = Arc::new(Mutex::new(State::load()?));
    maintenance::start(db.clone());
    if env::var_os("SHUN_HOME").is_none() && env::var_os("SHUN_USER_DATA").is_none() {
        tokio::spawn(browser::listen());
    }
    #[allow(unused_mut)]
    let mut listener = Server::bind(socket())?;
    tokio::spawn(schedules::watch(db.clone()));
    let (exit, mut exiting) = mpsc::channel::<()>(1);
    loop {
        tokio::select! {
        _=exiting.recv()=>break,
        result=listener.accept()=>{
        let (stream,_)=result?;let state=db.clone();let exit=exit.clone();
        tokio::spawn(async move{
            handle_connection(stream,state,exit).await;
        });
        }}
    }
    let _ = fs::remove_file(socket());
    Ok(())
}
#[tokio::main(worker_threads = 4)]
async fn main() -> Result<()> {
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077);
    }
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.first().map(String::as_str) {
        Some("--serve") => serve().await,
        Some("plugin") => plugin_package::cli(&args[1..]).await,
        Some("service") => {
            let method = match args.get(1).map(String::as_str) {
                Some("stop") => "service.stop",
                Some("status") | None => "hello",
                _ => bail!("Use service status or stop"),
            };
            // An idle desktop can quit before the service has started.
            let s = match dial(&socket()).await {
                Err(e) if method == "service.stop" && matches!(
                    e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) => {
                    println!("true");
                    return Ok(());
                }
                result => result.context("Shun is stopped")?,
            };
            println!(
                "{}",
                exchange(s, json!({"method":method,"input":{}})).await?
            );
            Ok(())
        }
        _ => tui::run(args).await,
    }
}
